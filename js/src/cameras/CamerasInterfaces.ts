// Shared shapes of the camera classes (no runtime imports, no cycles).

/** The frustum window of `setViewOffset` (PerspectiveCamera.view / OrthographicCamera.view). */
export interface CameraViewOffset {
  enabled: boolean;
  fullWidth: number;
  fullHeight: number;
  offsetX: number;
  offsetY: number;
  width: number;
  height: number;
}
