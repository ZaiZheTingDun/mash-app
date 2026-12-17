// The canvas and host are independent lazy routes, bound to one profile.
export const DEBUG_CANVAS_STATE_EVENT = "debug-canvas:state";
export const DEBUG_CANVAS_REQUEST_EVENT = "debug-canvas:request";

export function canvasLabel(host: string) {
  return host === "main" ? "debug-canvas" : `debug-canvas-${host}`;
}

export function hostLabel(canvas: string) {
  return canvas === "debug-canvas" ? "main" : canvas.replace(/^debug-canvas-/, "");
}
