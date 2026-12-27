// Turning a webcam frame or a scanned file into something small enough to live
// inside the database.
//
// Images are stored as base64 in an `attachments` row, which is what gets them
// into the encrypted backup and across to the other computer. The price is a
// hard size limit, so everything here downscales and re-encodes rather than
// keeping the original file.

/** Longest edge of a stored image, in pixels. */
export const MAX_EDGE = 1280;

/** Must stay at or below `nano_shared::MAX_ATTACHMENT_BASE64`. */
export const MAX_BASE64 = 700_000;

/** What we aim for; the quality ladder stops as soon as a frame fits. */
const TARGET_BASE64 = 220_000;

const QUALITY_LADDER = [0.72, 0.6, 0.48, 0.36, 0.25];

export interface CapturedImage {
  /** A `data:image/jpeg;base64,...` URL, ready to show in an `<img>`. */
  dataUrl: string;
  mime: "image/jpeg";
  width: number;
  height: number;
}

function scaled(width: number, height: number) {
  const longest = Math.max(width, height);
  if (longest <= MAX_EDGE || longest === 0) return { width, height };
  const factor = MAX_EDGE / longest;
  return { width: Math.round(width * factor), height: Math.round(height * factor) };
}

/**
 * Draw onto a canvas at the reduced size and encode, dropping quality until the
 * payload fits. `data:` URLs are used throughout rather than object URLs,
 * because the application's content-security policy allows `data:` images but
 * not `blob:` ones.
 */
function encode(source: CanvasImageSource, sourceWidth: number, sourceHeight: number): CapturedImage {
  const { width, height } = scaled(sourceWidth, sourceHeight);
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, width);
  canvas.height = Math.max(1, height);
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("ساخت تصویر ممکن نشد");
  ctx.drawImage(source, 0, 0, canvas.width, canvas.height);

  let dataUrl = "";
  for (const quality of QUALITY_LADDER) {
    dataUrl = canvas.toDataURL("image/jpeg", quality);
    if (base64Length(dataUrl) <= TARGET_BASE64) break;
  }
  if (base64Length(dataUrl) > MAX_BASE64) {
    throw new Error("حجم تصویر زیاد است؛ لطفاً تصویر کوچکتری انتخاب کنید");
  }
  return { dataUrl, mime: "image/jpeg", width: canvas.width, height: canvas.height };
}

export function base64Length(dataUrl: string) {
  const i = dataUrl.indexOf(";base64,");
  return i === -1 ? dataUrl.length : dataUrl.length - i - ";base64,".length;
}

/** Grab the current frame of a live `<video>` element. */
export function captureFrame(video: HTMLVideoElement): CapturedImage {
  const width = video.videoWidth || video.clientWidth;
  const height = video.videoHeight || video.clientHeight;
  if (!width || !height) throw new Error("تصویر دوربین آماده نیست");
  return encode(video, width, height);
}

/** Read a picked or scanned file and re-encode it to the stored size. */
export async function fileToImage(file: File): Promise<CapturedImage> {
  if (!file.type.startsWith("image/")) {
    throw new Error("فقط فایل تصویری قابل انتخاب است");
  }
  const bitmap = await loadBitmap(file);
  try {
    return encode(bitmap.source, bitmap.width, bitmap.height);
  } finally {
    bitmap.release();
  }
}

interface LoadedBitmap {
  source: CanvasImageSource;
  width: number;
  height: number;
  release: () => void;
}

/**
 * `createImageBitmap` is the fast path but is absent in jsdom and in older
 * WebView2 builds, so fall back to decoding an `<img>` from a data URL.
 */
async function loadBitmap(file: File): Promise<LoadedBitmap> {
  if (typeof createImageBitmap === "function") {
    try {
      const bitmap = await createImageBitmap(file);
      return { source: bitmap, width: bitmap.width, height: bitmap.height, release: () => bitmap.close() };
    } catch {
      // Fall through to the <img> path.
    }
  }
  const dataUrl = await readAsDataUrl(file);
  const img = await new Promise<HTMLImageElement>((resolve, reject) => {
    const el = new Image();
    el.onload = () => resolve(el);
    el.onerror = () => reject(new Error("خواندن فایل تصویر ممکن نشد"));
    el.src = dataUrl;
  });
  return {
    source: img,
    width: img.naturalWidth || img.width,
    height: img.naturalHeight || img.height,
    release: () => {},
  };
}

function readAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result ?? ""));
    reader.onerror = () => reject(new Error("خواندن فایل ممکن نشد"));
    reader.readAsDataURL(file);
  });
}

/** Whether this build can reach a camera at all. */
export function hasCamera() {
  return typeof navigator !== "undefined" && !!navigator.mediaDevices?.getUserMedia;
}
