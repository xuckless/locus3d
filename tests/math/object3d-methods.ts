// Argument-kind signatures of every Object3D prototype member and flag, for differential subjects whose class extends Object3D
// (also used by tests/math/object3d.test.ts for Object3D itself; subjects override `copy` to take their own class).
export const OBJECT3D_METHODS: Record<string, string> = {
  onBeforeShadow: '', onAfterShadow: '', onBeforeRender: '', onAfterRender: '',
  applyMatrix4: 'm4', applyQuaternion: 'q', setRotationFromAxisAngle: 'v3 ang', setRotationFromEuler: 'e', setRotationFromMatrix: 'm4',
  setRotationFromQuaternion: 'q', rotateOnAxis: 'v3 ang', rotateOnWorldAxis: 'v3 ang', rotateX: 'ang', rotateY: 'ang', rotateZ: 'ang',
  translateOnAxis: 'v3 n', translateX: 'n', translateY: 'n', translateZ: 'n', localToWorld: 'v3', worldToLocal: 'v3', lookAt: 'v3 | n n n',
  add: 'o3c | o3c o3c | ', remove: 'o3c | ', removeFromParent: '', clear: '', attach: 'o3c',
  getObjectById: 'n', getObjectByName: 'o3name', getObjectByProperty: 'o3prop o3val', getObjectsByProperty: 'o3prop o3val',
  getWorldPosition: 'v3', getWorldQuaternion: 'q', getWorldScale: 'v3', getWorldDirection: 'v3', raycast: '', intersectsFrustum: '',
  traverse: 'travfn', traverseVisible: 'travfn', traverseAncestors: 'travfn',
  updateMatrix: '', updateMatrixWorld: 'bool | ', updateWorldMatrix: 'bool bool | bool bool bool', toJSON: '', clone: 'bool | ',
  copy: 'o3t | o3t bool', dispose: '',
  '=matrixAutoUpdate': 'bool', '=matrixWorldAutoUpdate': 'bool', '=matrixWorldNeedsUpdate': 'bool', '=visible': 'bool', '=pivot': 'v3 | nul',
};

/** Object3D members whose own-property descriptors differ from three's by design (tests/compat/deviations.md items 1 and 2). */
export const OBJECT3D_DESCRIPTOR_DEVIATIONS = ['matrix', 'matrixWorld', 'matrixAutoUpdate', 'matrixWorldAutoUpdate', 'matrixWorldNeedsUpdate', 'visible', 'pivot'];

/** The Object3D members a subclass differential test re-runs (the full table is exercised on Object3D itself in object3d.test.ts). */
export const OBJECT3D_INHERITED_SUBSET = ['add', 'remove', 'attach', 'clone', 'toJSON', 'traverse', 'applyMatrix4', 'getWorldPosition', 'updateMatrixWorld', 'updateWorldMatrix', 'dispose', '=visible', '=matrixAutoUpdate'];

/** `OBJECT3D_INHERITED_SUBSET` signatures plus the Mesh-family `raycast` / `intersectsFrustum` argument kinds. */
export const RAYCASTABLE_BASE_METHODS: Record<string, string> = {
  ...Object.fromEntries(OBJECT3D_INHERITED_SUBSET.map((k) => [k, OBJECT3D_METHODS[k]!])), raycast: 'rc ints', intersectsFrustum: 'fr',
};
