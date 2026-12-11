// Rust tarafındaki (eko-core) serde yapılarının TypeScript karşılıkları.

export type LayerId = number;
export type BlendMode = "normal" | "multiply" | "screen" | "overlay" | "darken" | "lighten" | "soft-light" | "difference";
export type TextAlign = "left" | "center" | "right";
export type ShapeKind = "rect" | "rounded-rect" | "circle" | "ellipse" | "triangle" | "line" | "arrow";
export type Anchor =
  | "top-left" | "top" | "top-right"
  | "left" | "center" | "right"
  | "bottom-left" | "bottom" | "bottom-right";
export type FitMode = "cover" | "contain";
export type SelMode = "replace" | "add" | "subtract" | "intersect";
export type ImageFormat = "png" | "jpeg" | "webp";

export interface Transform { cx: number; cy: number; sx: number; sy: number; rotation: number }
export interface RectF { x: number; y: number; w: number; h: number }

export interface Shadow { color: string; dx: number; dy: number; blur: number }

export interface TextProps {
  text: string;
  fontFamily: string;
  fontSize: number;
  color: string;
  align: TextAlign;
  lineHeight: number;
  bold: boolean;
  italic: boolean;
  shadow: Shadow | null;
}

export interface ShapeProps {
  kind: ShapeKind;
  w: number;
  h: number;
  fill: string | null;
  stroke: string | null;
  strokeWidth: number;
  radius: number;
  shadow: Shadow | null;
}

export interface LayerDto {
  id: LayerId;
  name: string;
  kind: "raster" | "text" | "shape" | "group";
  visible: boolean;
  locked: boolean;
  effectiveLocked: boolean;
  opacity: number;
  blend: BlendMode;
  clip: boolean;
  transform: Transform;
  boxW: number;
  boxH: number;
  bounds: RectF | null;
  mask: { enabled: boolean; rev: number } | null;
  rev: number;
  text: TextProps | null;
  shape: ShapeProps | null;
  warning: string | null;
  children: LayerDto[] | null;
  expanded: boolean;
}

export interface DocState {
  open: boolean;
  docId: string;
  width: number;
  height: number;
  title: string;
  path: string | null;
  dirty: boolean;
  canUndo: boolean;
  canRedo: boolean;
  undoLabel: string | null;
  redoLabel: string | null;
  layers: LayerDto[];
  selection: { x: number; y: number; w: number; h: number } | null;
  strokeActive: boolean;
  adjustPreview: LayerId | null;
  warnings: string[];
  guides: Guide[];
  change: number;
}

/** Kılavuz çizgisi: horizontal ise pos bir y değeridir, değilse x. */
export interface Guide { horizontal: boolean; pos: number }

export interface BrushParams { size: number; hardness: number; opacity: number; color: string; erase: boolean }

export interface AdjustParams {
  brightness: number;
  contrast: number;
  saturation: number;
  temperature: number;
  grayscale: boolean;
  blur: number;
  sharpen: number;
}

export type OutputSize =
  | { mode: "document" }
  | { mode: "custom"; width: number; height: number; fit: FitMode; anchor: Anchor; padding: string | null }
  | { mode: "percent"; percent: number };

export interface EncodeOptions {
  jpegQuality: number;
  jpegBackground: string;
  webpQuality: number;
  webpLossless: boolean;
  pngLevel: number;
}

export interface CompressRequest {
  format: ImageFormat;
  mode: "quality" | "target-size";
  quality: number;
  targetBytes: number;
  png: { level: number; allowColorReduction: boolean; maxColors: number };
  jpegBackground: string;
}

export interface CompressReport {
  format: ImageFormat;
  width: number;
  height: number;
  size: number;
  reached: boolean | null;
  targetBytes: number | null;
  setting: string;
  qualityUsed: number | null;
  colorsUsed: number | null;
  attempts: { label: string; bytes: number }[];
  message: string;
  suggestions: string[];
}

export interface CompressStart {
  job: number;
  report: CompressReport;
  sourceFileBytes: number | null;
  rawBytes: number;
}

export interface ExportResult { path: string; bytes: number; width: number; height: number }

export interface RecoveryMeta { docId: string; title: string; originalPath: string | null; savedAtUnix: number }

export interface ViewArg { outW: number; outH: number; x0: number; y0: number; scale: number }

export type Tool =
  | "move" | "marquee-rect" | "marquee-ellipse" | "lasso" | "wand"
  | "crop" | "brush" | "eraser" | "eyedropper" | "text" | "shape" | "hand" | "zoom";
