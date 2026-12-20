// Supply Shock Treasury - view-only document viewer helper for the Documents page.
//
// Self-hosted and same-origin only. There is no PDF.js, no Web Worker, and no
// external CDN. A document is a folder with a manifest.json listing page images
// that were already flattened and watermarked:
//   { "pages": [ { "src": "/documents/ppm/page-1.jpg", "width": 612, "height": 792 } ] }
//
// This file is served from /ppm-viewer.js (source: public/ppm-viewer.js).
// It is NEVER referenced from index.html. src/main.rs injects it as a
// <script type="module"> only when the Documents page is unlocked
// (DOCUMENTS_OPEN == true).
//
// Pages are drawn onto a <canvas>. There is no browser PDF toolbar, no download
// link, no print, and no text layer. A subtle repeating diagonal watermark is
// stamped into the canvas pixels after each page is drawn.

const WATERMARK_TEXT = "CONFIDENTIAL \u2022 NOT FOR DISTRIBUTION \u2022 SST";
const MAX_CANVAS_PIXELS = 16777216; // stay under common mobile canvas limits

let manifest = null; // { pages: [{ src, width, height }] }
const imageCache = new Map(); // src -> Promise<HTMLImageElement>
let generation = 0;

function sameOriginUrl(src, base) {
  const url = new URL(src, base);
  if (url.origin !== window.location.origin) {
    throw new Error("Document files must be served from this site.");
  }
  return url.href;
}

function loadImage(src) {
  if (!imageCache.has(src)) {
    const promise = new Promise((resolve, reject) => {
      const img = new Image();
      img.decoding = "async";
      img.onload = () => {
        if (img.naturalWidth > 0 && img.naturalHeight > 0) resolve(img);
        else reject(new Error("A page image was empty."));
      };
      img.onerror = () => {
        imageCache.delete(src);
        reject(new Error("A page image could not be loaded."));
      };
      img.src = src;
    });
    imageCache.set(src, promise);
  }
  return imageCache.get(src);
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
  const text = (typeof viewer !== "undefined" && viewer && viewer.watermark) ? viewer.watermark : WATERMARK_TEXT;
  const stepX = ctx.measureText(text).width + size * 3;
  const stepY = size * 5;
  const reach = Math.sqrt(width * width + height * height) / 2 + stepX;
  let row = 0;
  for (let y = -reach; y <= reach; y += stepY, row += 1) {
    const shift = row % 2 === 0 ? 0 : stepX / 2;
    for (let x = -reach; x <= reach; x += stepX) {
      ctx.fillText(text, x + shift, y);
    }
  }
  ctx.restore();
}

function pageEntry(pageNumber) {
  if (!manifest) throw new Error("No document is loaded");
  const entry = manifest.pages[pageNumber - 1];
  if (!entry) throw new Error("That page does not exist.");
  return entry;
}

const viewer = {
  watermark: WATERMARK_TEXT,

  /** Loads the manifest and resolves with its page count. */
  async open(manifestUrl) {
    await viewer.close();
    const url = sameOriginUrl(manifestUrl, window.location.href);
    const response = await fetch(url, { cache: "no-cache", credentials: "same-origin" });
    if (!response.ok) {
      throw new Error("The document list could not be loaded (HTTP " + response.status + ").");
    }
    let data;
    try {
      data = await response.json();
    } catch (_) {
      throw new Error("The document list is not valid.");
    }
    if (!data || !Array.isArray(data.pages) || data.pages.length === 0) {
      throw new Error("The document has no pages.");
    }
    const pages = data.pages.map((p) => {
      if (!p || typeof p.src !== "string") throw new Error("The document list is not valid.");
      const width = Number(p.width) > 0 ? Number(p.width) : 612;
      const height = Number(p.height) > 0 ? Number(p.height) : 792;
      return { src: sameOriginUrl(p.src, url), width, height };
    });
    manifest = { pages };
    if (typeof data.watermark === "string" && data.watermark.trim()) {
      viewer.watermark = data.watermark.trim();
    } else {
      viewer.watermark = WATERMARK_TEXT;
    }
    // Load page 1 now so a missing image is reported as a load error, and
    // warm the cache for the next page.
    await loadImage(pages[0].src);
    if (pages[1]) loadImage(pages[1].src).catch(() => {});
    return pages.length;
  },

  /** Page size in CSS points at scale 1: { width, height }. */
  async pageSize(pageNumber) {
    const entry = pageEntry(pageNumber);
    return { width: entry.width, height: entry.height };
  },

  /**
   * Draws one page image into the canvas at the given CSS scale, fitted to the
   * device pixel ratio, then stamps the subtle watermark into the pixels.
   * Resolves false if a newer render superseded this one.
   */
  async render(canvas, pageNumber, cssScale) {
    const entry = pageEntry(pageNumber);
    const mine = ++generation;
    const img = await loadImage(entry.src);
    if (mine !== generation) return false;

    const cssWidth = entry.width * cssScale;
    const cssHeight = entry.height * cssScale;
    let ratio = window.devicePixelRatio || 1;
    const pixels = cssWidth * cssHeight * ratio * ratio;
    if (pixels > MAX_CANVAS_PIXELS) {
      ratio = Math.max(1, ratio * Math.sqrt(MAX_CANVAS_PIXELS / pixels));
    }
    canvas.width = Math.max(1, Math.floor(cssWidth * ratio));
    canvas.height = Math.max(1, Math.floor(cssHeight * ratio));
    canvas.style.width = Math.floor(cssWidth) + "px";
    canvas.style.height = Math.floor(cssHeight) + "px";

    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("This browser cannot draw the page.");
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.fillStyle = "#ffffff";
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = "high";
    ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
    stampWatermark(ctx, canvas.width, canvas.height);

    // Warm the cache for the neighbouring pages.
    const next = manifest.pages[pageNumber];
    const prev = manifest.pages[pageNumber - 2];
    if (next) loadImage(next.src).catch(() => {});
    if (prev) loadImage(prev.src).catch(() => {});
    return true;
  },

  /** Drops the loaded document and clears the image cache. */
  async close() {
    generation += 1;
    manifest = null;
    imageCache.clear();
  },
};

globalThis.sstPpmViewer = viewer;
