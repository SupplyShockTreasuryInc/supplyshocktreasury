// Supply Shock Treasury - view-only document viewer helper (PDF.js) for the Documents page.
//
// This file is served from /ppm-viewer.js (source: public/ppm-viewer.js).
// It is NEVER referenced from index.html. src/main.rs injects it as a
// <script type="module"> only when the Documents page is unlocked
// (DOCUMENTS_OPEN == true). While the Documents page is locked, neither this
// file, PDF.js, nor any document PDF is requested.
//
// It renders pages onto a <canvas>. There is no browser PDF toolbar, no
// download, no print, and no text layer. After each page is drawn, the
// repeating diagonal watermark is stamped directly into the canvas pixels.

const PDFJS_VERSION = "6.5.438";
const PDFJS_BASE = "https://cdn.jsdelivr.net/npm/pdfjs-dist@" + PDFJS_VERSION + "/";
const WATERMARK_TEXT = "CONFIDENTIAL \u2022 NOT FOR DISTRIBUTION \u2022 SST";
const MAX_CANVAS_PIXELS = 16777216; // stay under common mobile canvas limits

let pdfjsPromise = null;
let loadingTask = null;
let pdfDoc = null;
let renderTask = null;
let generation = 0;

function loadPdfJs() {
  if (!pdfjsPromise) {
    pdfjsPromise = import(PDFJS_BASE + "build/pdf.min.mjs").then((lib) => {
      lib.GlobalWorkerOptions.workerSrc = PDFJS_BASE + "build/pdf.worker.min.mjs";
      return lib;
    });
    pdfjsPromise.catch(() => {
      pdfjsPromise = null;
    });
  }
  return pdfjsPromise;
}

function stampWatermark(ctx, width, height) {
  const size = Math.max(14, Math.round(width / 34));
  ctx.save();
  ctx.globalAlpha = 0.08;
  ctx.fillStyle = "#8b1a1a";
  ctx.font = "bold " + size + "px 'Times New Roman', Times, serif";
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.translate(width / 2, height / 2);
  ctx.rotate(-Math.PI / 6);
  const stepX = ctx.measureText(WATERMARK_TEXT).width + size * 3;
  const stepY = size * 5;
  const reach = Math.sqrt(width * width + height * height) / 2 + stepX;
  let row = 0;
  for (let y = -reach; y <= reach; y += stepY, row += 1) {
    const shift = row % 2 === 0 ? 0 : stepX / 2;
    for (let x = -reach; x <= reach; x += stepX) {
      ctx.fillText(WATERMARK_TEXT, x + shift, y);
    }
  }
  ctx.restore();
}

async function cancelRender() {
  if (renderTask) {
    const task = renderTask;
    renderTask = null;
    try {
      task.cancel();
      await task.promise;
    } catch (_) {
      // RenderingCancelledException is expected.
    }
  }
}

const viewer = {
  watermark: WATERMARK_TEXT,

  /** Loads the PDF and resolves with its page count. */
  async open(url) {
    const lib = await loadPdfJs();
    await viewer.close();
    loadingTask = lib.getDocument({
      url,
      // Do not expose embedded links or attachments as actions.
      enableXfa: false,
      isEvalSupported: false,
    });
    pdfDoc = await loadingTask.promise;
    return pdfDoc.numPages;
  },

  /** Page size in PDF points at scale 1: { width, height }. */
  async pageSize(pageNumber) {
    if (!pdfDoc) throw new Error("No document is loaded");
    const page = await pdfDoc.getPage(pageNumber);
    const vp = page.getViewport({ scale: 1 });
    return { width: vp.width, height: vp.height };
  },

  /**
   * Renders one page into the canvas at the given CSS scale, fitted to the
   * device pixel ratio, then bakes the watermark into the pixels.
   * Resolves false if a newer render superseded this one.
   */
  async render(canvas, pageNumber, cssScale) {
    if (!pdfDoc) throw new Error("No document is loaded");
    const mine = ++generation;
    await cancelRender();
    if (mine !== generation) return false;
    const page = await pdfDoc.getPage(pageNumber);
    if (mine !== generation) return false;

    const viewport = page.getViewport({ scale: cssScale });
    let ratio = window.devicePixelRatio || 1;
    const pixels = viewport.width * viewport.height * ratio * ratio;
    if (pixels > MAX_CANVAS_PIXELS) {
      ratio = Math.max(1, ratio * Math.sqrt(MAX_CANVAS_PIXELS / pixels));
    }
    canvas.width = Math.max(1, Math.floor(viewport.width * ratio));
    canvas.height = Math.max(1, Math.floor(viewport.height * ratio));
    canvas.style.width = Math.floor(viewport.width) + "px";
    canvas.style.height = Math.floor(viewport.height) + "px";

    const task = page.render({
      canvas,
      viewport,
      transform: ratio !== 1 ? [ratio, 0, 0, ratio, 0, 0] : undefined,
      annotationMode: 0, // AnnotationMode.DISABLE: no link annotations drawn
    });
    renderTask = task;
    try {
      await task.promise;
    } catch (err) {
      if (err && err.name === "RenderingCancelledException") return false;
      throw err;
    } finally {
      if (renderTask === task) renderTask = null;
    }
    if (mine !== generation) return false;
    const ctx = canvas.getContext("2d");
    stampWatermark(ctx, canvas.width, canvas.height);
    return true;
  },

  /** Drops the loaded document and frees worker memory. */
  async close() {
    generation += 1;
    await cancelRender();
    const task = loadingTask;
    loadingTask = null;
    pdfDoc = null;
    if (task) {
      try {
        await task.destroy();
      } catch (_) {
        // ignore
      }
    }
  },
};

globalThis.sstPpmViewer = viewer;
