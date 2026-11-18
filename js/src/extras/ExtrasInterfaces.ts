// Minimal structural shapes of out-of-scope Three classes that extras code accepts (no runtime imports, no cycles).

/** What Controls stores as its controlled object: nothing is read from it, so any Object3D (or camera) fits. */
export interface ControlsObjectLike {}

/** What ShapeUtils reads from contour points: coordinates and `equals` (a Vector2 satisfies it). */
export interface ContourPointLike {
  readonly x: number;
  readonly y: number;
  equals( v: ContourPointLike ): boolean;
}

/** What TextureUtils.contain / cover / fill read and write on a Texture: its image size, repeat and offset. */
export interface TextureLike {
  // Texture.image is typed `unknown` by @types/three; only `image.width` / `image.height` are read, when `image` is truthy.
  image?: any;
  repeat: { x: number; y: number };
  offset: { x: number; y: number };
}

/** What CurvePath reads from a curve's points (Vector2 or Vector3): the `isVector2` flag and `equals`. */
export interface CurvePointLike {
  readonly isVector2?: boolean | undefined;
  equals( v: any ): boolean;
}

/** The kind flags (and spline points) CurvePath.getPoints reads from each curve to pick a sampling resolution. */
export interface CurveKindLike {
  readonly isEllipseCurve?: boolean | undefined;
  readonly isLineCurve?: boolean | undefined;
  readonly isLineCurve3?: boolean | undefined;
  readonly isSplineCurve?: boolean | undefined;
  readonly points?: readonly unknown[] | undefined;
}

/** What ImageUtils.sRGBToLinear reads from raw image data: a copyable numeric `data` array (typed arrays satisfy it). */
export interface ImageDataLike {
  data: { slice( start?: number, end?: number ): ImageDataLike[ 'data' ]; length: number; [ index: number ]: number };
  width: number;
  height: number;
}
