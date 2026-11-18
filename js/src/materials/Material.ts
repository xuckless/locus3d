// Base class of all materials: render state (blending, depth, stencil, clipping, ...), versioning and (de)serialization; behaviour-identical to three.js Material.
// Translated from three.js r187 src/materials/Material.js

import { Color } from '../math/Color.ts';
import type { ColorRepresentation } from '../math/Color.ts';
import { EventDispatcher } from '../core/EventDispatcher.ts';
import { FrontSide, NormalBlending, LessEqualDepth, AddEquation, OneMinusSrcAlphaFactor, SrcAlphaFactor, AlwaysStencilFunc, KeepStencilOp } from '../constants.ts';
import type {
  Blending,
  BlendingDstFactor,
  BlendingEquation,
  BlendingSrcFactor,
  Combine,
  DepthModes,
  DepthPackingStrategies,
  NormalMapTypes,
  Side,
  StencilFunc,
  StencilOp,
} from '../constants.ts';
import { generateUUID } from '../math/MathUtils.ts';
import { warn } from '../utils.ts';
import { Vector2 } from '../math/Vector2.ts';
import type { Vector2Tuple } from '../math/Vector2.ts';
import { Plane } from '../math/Plane.ts';
import type { PlaneJSON } from '../math/Plane.ts';
import type { EulerTuple } from '../math/Euler.ts';
import type { Texture, TextureJSON } from '../textures/Texture.ts';
import type { TextureSourceJSON } from '../textures/TextureSource.ts';
import type { TextureSerializationMeta } from '../textures/TexturesInterfaces.ts';
import type {
  MaterialCameraLike,
  MaterialGeometryLike,
  MaterialGroupLike,
  MaterialObjectLike,
  MaterialProgramParametersLike,
  MaterialRendererLike,
  MaterialSceneLike,
} from './MaterialsInterfaces.ts';

let _materialId = 0;

export interface MaterialProperties {
  name: string;
  blending: Blending;
  side: Side;
  vertexColors: boolean;
  opacity: number;
  transparent: boolean;
  alphaHash: boolean;
  blendSrc: BlendingSrcFactor;
  blendDst: BlendingDstFactor;
  blendEquation: BlendingEquation;
  blendSrcAlpha: BlendingSrcFactor | null;
  blendDstAlpha: BlendingDstFactor | null;
  blendEquationAlpha: BlendingEquation | null;
  blendColor: Color;
  blendAlpha: number;
  depthFunc: DepthModes;
  depthTest: boolean;
  depthWrite: boolean;
  stencilWriteMask: number;
  stencilFunc: StencilFunc;
  stencilRef: number;
  stencilFuncMask: number;
  stencilFail: StencilOp;
  stencilZFail: StencilOp;
  stencilZPass: StencilOp;
  stencilWrite: boolean;
  clippingPlanes: Array<Plane> | null;
  clipIntersection: boolean;
  clipShadows: boolean;
  shadowSide: Side | null;
  colorWrite: boolean;
  precision: ( 'highp' | 'mediump' | 'lowp' ) | null;
  polygonOffset: boolean;
  polygonOffsetFactor: number;
  polygonOffsetUnits: number;
  dithering: boolean;
  alphaToCoverage: boolean;
  premultipliedAlpha: boolean;
  forceSinglePass: boolean;
  allowOverride: boolean;
  visible: boolean;
  toneMapped: boolean;
  userData: Record<string, any>;
  alphaTest: number;
}

/** Turns every `Color` property into the `ColorRepresentation` the constructor / `setValues` accept. */
export type MapColorPropertiesToColorRepresentations<T> = {
  [P in keyof T]: T[P] extends Color ? ColorRepresentation : T[P];
};

export interface MaterialParameters extends Partial<MapColorPropertiesToColorRepresentations<MaterialProperties>> {}

export interface MaterialJSON {
  metadata: { version: number; type: string; generator: string };
  uuid: string;
  type: string;
  name?: string;
  color?: number;
  roughness?: number;
  metalness?: number;
  sheen?: number;
  sheenColor?: number;
  sheenRoughness?: number;
  emissive?: number;
  emissiveIntensity?: number;
  specular?: number;
  specularIntensity?: number;
  specularColor?: number;
  shininess?: number;
  clearcoat?: number;
  clearcoatRoughness?: number;
  clearcoatMap?: string;
  clearcoatRoughnessMap?: string;
  clearcoatNormalMap?: string;
  clearcoatNormalScale?: Vector2Tuple;
  diffuseRoughness?: number;
  diffuseRoughnessMap?: string;
  dispersion?: number;
  iridescence?: number;
  iridescenceIOR?: number;
  iridescenceThicknessMinimum?: number;
  iridescenceThicknessMaximum?: number;
  iridescenceMap?: string;
  iridescenceThicknessMap?: string;
  anisotropy?: number;
  anisotropyRotation?: number;
  anisotropyMap?: string;
  map?: string;
  matcap?: string;
  alphaMap?: string;
  lightMap?: string;
  lightMapIntensity?: number;
  aoMap?: string;
  aoMapIntensity?: number;
  bumpMap?: string;
  bumpScale?: number;
  normalMap?: string;
  normalMapType?: NormalMapTypes;
  normalScale?: Vector2Tuple;
  displacementMap?: string;
  displacementScale?: number;
  displacementBias?: number;
  roughnessMap?: string;
  metalnessMap?: string;
  emissiveMap?: string;
  specularMap?: string;
  specularIntensityMap?: string;
  specularColorMap?: string;
  envMap?: string;
  combine?: Combine;
  envMapRotation?: EulerTuple;
  envMapIntensity?: number;
  reflectivity?: number;
  refractionRatio?: number;
  gradientMap?: string;
  transmission?: number;
  transmissionMap?: string;
  thickness?: number;
  thicknessMap?: string;
  attenuationDistance?: number;
  attenuationColor?: number;
  size?: number;
  shadowSide?: number;
  sizeAttenuation?: boolean;
  blending?: Blending;
  side?: Side;
  vertexColors?: boolean;
  opacity?: number;
  transparent?: boolean;
  blendSrc?: BlendingSrcFactor;
  blendDst?: BlendingDstFactor;
  blendEquation?: BlendingEquation;
  blendSrcAlpha?: number | null;
  blendDstAlpha?: number | null;
  blendEquationAlpha?: number | null;
  blendColor?: number;
  blendAlpha?: number;
  depthFunc?: DepthModes;
  depthTest?: boolean;
  depthWrite?: boolean;
  colorWrite?: boolean;
  clippingPlanes?: PlaneJSON[];
  clipIntersection?: boolean;
  clipShadows?: boolean;
  stencilWriteMask?: number;
  stencilFunc?: StencilFunc;
  stencilRef?: number;
  stencilFuncMask?: number;
  stencilFail?: StencilOp;
  stencilZFail?: StencilOp;
  stencilZPass?: StencilOp;
  stencilWrite?: boolean;
  rotation?: number;
  depthPacking?: DepthPackingStrategies;
  polygonOffset?: boolean;
  polygonOffsetFactor?: number;
  polygonOffsetUnits?: number;
  linewidth?: number;
  linecap?: string;
  linejoin?: string;
  dashSize?: number;
  gapSize?: number;
  scale?: number;
  dithering?: boolean;
  alphaTest?: number;
  alphaHash?: boolean;
  alphaToCoverage?: boolean;
  premultipliedAlpha?: boolean;
  forceSinglePass?: boolean;
  wireframe?: boolean;
  wireframeLinewidth?: number;
  wireframeLinecap?: string;
  wireframeLinejoin?: string;
  flatShading?: boolean;
  visible?: boolean;
  toneMapped?: boolean;
  fog?: boolean;
  userData?: Record<string, unknown>;
  textures?: Array<Omit<TextureJSON, 'metadata'>>;
  images?: TextureSourceJSON[];
}

export interface MaterialEventMap {
  dispose: {};
}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
// `alphaTest` is the class accessor below; `id` / `isMaterial` are declared on the class.
export interface Material<TEventMap extends MaterialEventMap = MaterialEventMap> extends Omit<MaterialProperties, 'alphaTest'> {
  uuid: string;
  type: string;
  version: number;
  defines?: Record<string, unknown> | undefined;
  // Internal storage of the `alphaTest` accessor: optional so that @types/three's declaration (which omits it) stays assignable to this class.
  _alphaTest?: number;
}

export class Material<TEventMap extends MaterialEventMap = MaterialEventMap> extends EventDispatcher<TEventMap> {

  declare readonly isMaterial: boolean;

  declare readonly id: number;

  constructor() {

    super();

    this.isMaterial = true;

    Object.defineProperty( this, 'id', { value: _materialId ++ } );

    this.uuid = generateUUID();

    this.name = '';

    this.type = 'Material';

    this.blending = NormalBlending;

    this.side = FrontSide;

    this.vertexColors = false;

    this.opacity = 1;

    this.transparent = false;

    this.alphaHash = false;

    this.blendSrc = SrcAlphaFactor;

    this.blendDst = OneMinusSrcAlphaFactor;

    this.blendEquation = AddEquation;

    this.blendSrcAlpha = null;

    this.blendDstAlpha = null;

    this.blendEquationAlpha = null;

    this.blendColor = new Color( 0, 0, 0 );

    this.blendAlpha = 0;

    this.depthFunc = LessEqualDepth;

    this.depthTest = true;

    this.depthWrite = true;

    this.stencilWriteMask = 0xff;

    this.stencilFunc = AlwaysStencilFunc;

    this.stencilRef = 0;

    this.stencilFuncMask = 0xff;

    this.stencilFail = KeepStencilOp;

    this.stencilZFail = KeepStencilOp;

    this.stencilZPass = KeepStencilOp;

    this.stencilWrite = false;

    this.clippingPlanes = null;

    this.clipIntersection = false;

    this.clipShadows = false;

    this.shadowSide = null;

    this.colorWrite = true;

    this.precision = null; // override the renderer's default precision for this material

    this.polygonOffset = false;

    this.polygonOffsetFactor = 0;

    this.polygonOffsetUnits = 0;

    this.dithering = false;

    this.alphaToCoverage = false;

    this.premultipliedAlpha = false;

    this.forceSinglePass = false;

    this.allowOverride = true;

    this.visible = true;

    this.toneMapped = true;

    this.userData = {};

    this.version = 0;

    this._alphaTest = 0;

  }

  get alphaTest(): number {

    return this._alphaTest!;

  }

  set alphaTest( value: number ) {

    if ( this._alphaTest! > 0 !== value > 0 ) {

      this.version ++;

    }

    this._alphaTest = value;

  }

  // Rest tuples keep `length` 0, as three's parameter-less (commented) signatures do.
  onBeforeRender( ..._args: [ renderer: MaterialRendererLike, scene: MaterialSceneLike, camera: MaterialCameraLike, geometry: MaterialGeometryLike, object: MaterialObjectLike, group: MaterialGroupLike ] ): void {}

  onBeforeCompile( ..._args: [ shaderobject: MaterialProgramParametersLike, renderer: MaterialRendererLike ] ): void {}

  customProgramCacheKey(): string {

    return this.onBeforeCompile.toString();

  }

  setValues( values?: MaterialParameters ): void {

    if ( values === undefined ) return;

    for ( const key in values ) {

      const newValue = ( values as Record<string, any> )[ key ];

      if ( newValue === undefined ) {

        warn( `Material: parameter '${ key }' has value of undefined.` );
        continue;

      }

      const currentValue = ( this as Record<string, any> )[ key ];

      if ( currentValue === undefined ) {

        warn( `Material: '${ key }' is not a property of THREE.${ this.type }.` );
        continue;

      }

      if ( currentValue && currentValue.isColor ) {

        currentValue.set( newValue );

      } else if (
        ( ( currentValue && currentValue.isVector2 ) && ( newValue && newValue.isVector2 ) ) ||
        ( ( currentValue && currentValue.isEuler ) && ( newValue && newValue.isEuler ) ) ||
        ( ( currentValue && currentValue.isVector3 ) && ( newValue && newValue.isVector3 ) )
      ) {

        currentValue.copy( newValue );

      } else {

        ( this as Record<string, any> )[ key ] = newValue;

      }

    }

  }

  toJSON( meta?: TextureSerializationMeta | string ): MaterialJSON;
  toJSON( this: any, meta?: TextureSerializationMeta | string ): any {

    const isRootObject = ( meta === undefined || typeof meta === 'string' );

    if ( isRootObject ) {

      meta = {
        textures: {},
        images: {}
      };

    }

    const data: Record<string, any> = {
      metadata: {
        version: 4.7,
        type: 'Material',
        generator: 'Material.toJSON'
      }
    };

    // standard Material serialization

    data.uuid = this.uuid;
    data.type = this.type;

    data.blending = this.blending;
    data.side = this.side;
    data.shadowSide = this.shadowSide;
    data.vertexColors = this.vertexColors;

    data.opacity = this.opacity;
    data.transparent = this.transparent;

    data.blendSrc = this.blendSrc;
    data.blendDst = this.blendDst;
    data.blendEquation = this.blendEquation;
    data.blendSrcAlpha = this.blendSrcAlpha;
    data.blendDstAlpha = this.blendDstAlpha;
    data.blendEquationAlpha = this.blendEquationAlpha;
    data.blendColor = this.blendColor.getHex();
    data.blendAlpha = this.blendAlpha;

    data.depthFunc = this.depthFunc;
    data.depthTest = this.depthTest;
    data.depthWrite = this.depthWrite;
    data.colorWrite = this.colorWrite;

    data.clipIntersection = this.clipIntersection;
    data.clipShadows = this.clipShadows;

    data.stencilWriteMask = this.stencilWriteMask;
    data.stencilFunc = this.stencilFunc;
    data.stencilRef = this.stencilRef;
    data.stencilFuncMask = this.stencilFuncMask;
    data.stencilFail = this.stencilFail;
    data.stencilZFail = this.stencilZFail;
    data.stencilZPass = this.stencilZPass;
    data.stencilWrite = this.stencilWrite;

    data.polygonOffset = this.polygonOffset;
    data.polygonOffsetFactor = this.polygonOffsetFactor;
    data.polygonOffsetUnits = this.polygonOffsetUnits;

    data.dithering = this.dithering;

    data.alphaTest = this.alphaTest;
    data.alphaHash = this.alphaHash;
    data.alphaToCoverage = this.alphaToCoverage;
    data.premultipliedAlpha = this.premultipliedAlpha;
    data.forceSinglePass = this.forceSinglePass;
    data.allowOverride = this.allowOverride;

    data.visible = this.visible;
    data.toneMapped = this.toneMapped;

    data.name = this.name;

    if ( this.color && this.color.isColor ) data.color = this.color.getHex();

    if ( this.roughness !== undefined ) data.roughness = this.roughness;
    if ( this.metalness !== undefined ) data.metalness = this.metalness;

    if ( this.sheen !== undefined ) data.sheen = this.sheen;
    if ( this.sheenColor && this.sheenColor.isColor ) data.sheenColor = this.sheenColor.getHex();
    if ( this.sheenRoughness !== undefined ) data.sheenRoughness = this.sheenRoughness;
    if ( this.emissive && this.emissive.isColor ) data.emissive = this.emissive.getHex();
    if ( this.emissiveIntensity !== undefined ) data.emissiveIntensity = this.emissiveIntensity;

    if ( this.specular && this.specular.isColor ) data.specular = this.specular.getHex();
    if ( this.specularIntensity !== undefined ) data.specularIntensity = this.specularIntensity;
    if ( this.specularColor && this.specularColor.isColor ) data.specularColor = this.specularColor.getHex();
    if ( this.shininess !== undefined ) data.shininess = this.shininess;
    if ( this.clearcoat !== undefined ) data.clearcoat = this.clearcoat;
    if ( this.clearcoatRoughness !== undefined ) data.clearcoatRoughness = this.clearcoatRoughness;
    if ( this.diffuseRoughness !== undefined ) data.diffuseRoughness = this.diffuseRoughness;

    if ( this.diffuseRoughnessMap && this.diffuseRoughnessMap.isTexture ) {

      data.diffuseRoughnessMap = this.diffuseRoughnessMap.toJSON( meta ).uuid;

    }

    if ( this.clearcoatMap && this.clearcoatMap.isTexture ) {

      data.clearcoatMap = this.clearcoatMap.toJSON( meta ).uuid;

    }

    if ( this.clearcoatRoughnessMap && this.clearcoatRoughnessMap.isTexture ) {

      data.clearcoatRoughnessMap = this.clearcoatRoughnessMap.toJSON( meta ).uuid;

    }

    if ( this.clearcoatNormalMap && this.clearcoatNormalMap.isTexture ) {

      data.clearcoatNormalMap = this.clearcoatNormalMap.toJSON( meta ).uuid;
      data.clearcoatNormalScale = this.clearcoatNormalScale.toArray();

    }

    if ( this.sheenColorMap && this.sheenColorMap.isTexture ) {

      data.sheenColorMap = this.sheenColorMap.toJSON( meta ).uuid;

    }

    if ( this.sheenRoughnessMap && this.sheenRoughnessMap.isTexture ) {

      data.sheenRoughnessMap = this.sheenRoughnessMap.toJSON( meta ).uuid;

    }

    if ( this.dispersion !== undefined ) data.dispersion = this.dispersion;
    if ( this.retroreflectivity !== undefined ) data.retroreflectivity = this.retroreflectivity;

    if ( this.iridescence !== undefined ) data.iridescence = this.iridescence;
    if ( this.iridescenceIOR !== undefined ) data.iridescenceIOR = this.iridescenceIOR;
    if ( this.iridescenceThicknessMinimum !== undefined ) data.iridescenceThicknessMinimum = this.iridescenceThicknessMinimum;
    if ( this.iridescenceThicknessMaximum !== undefined ) data.iridescenceThicknessMaximum = this.iridescenceThicknessMaximum;

    if ( this.iridescenceMap && this.iridescenceMap.isTexture ) {

      data.iridescenceMap = this.iridescenceMap.toJSON( meta ).uuid;

    }

    if ( this.iridescenceThicknessMap && this.iridescenceThicknessMap.isTexture ) {

      data.iridescenceThicknessMap = this.iridescenceThicknessMap.toJSON( meta ).uuid;

    }

    if ( this.anisotropy !== undefined ) data.anisotropy = this.anisotropy;
    if ( this.anisotropyRotation !== undefined ) data.anisotropyRotation = this.anisotropyRotation;

    if ( this.anisotropyMap && this.anisotropyMap.isTexture ) {

      data.anisotropyMap = this.anisotropyMap.toJSON( meta ).uuid;

    }

    if ( this.map && this.map.isTexture ) data.map = this.map.toJSON( meta ).uuid;
    if ( this.matcap && this.matcap.isTexture ) data.matcap = this.matcap.toJSON( meta ).uuid;
    if ( this.alphaMap && this.alphaMap.isTexture ) data.alphaMap = this.alphaMap.toJSON( meta ).uuid;

    if ( this.lightMap && this.lightMap.isTexture ) {

      data.lightMap = this.lightMap.toJSON( meta ).uuid;
      data.lightMapIntensity = this.lightMapIntensity;

    }

    if ( this.aoMap && this.aoMap.isTexture ) {

      data.aoMap = this.aoMap.toJSON( meta ).uuid;
      data.aoMapIntensity = this.aoMapIntensity;

    }

    if ( this.bumpMap && this.bumpMap.isTexture ) {

      data.bumpMap = this.bumpMap.toJSON( meta ).uuid;
      data.bumpScale = this.bumpScale;

    }

    if ( this.normalMap && this.normalMap.isTexture ) {

      data.normalMap = this.normalMap.toJSON( meta ).uuid;
      data.normalMapType = this.normalMapType;
      data.normalScale = this.normalScale.toArray();

    }

    if ( this.displacementMap && this.displacementMap.isTexture ) {

      data.displacementMap = this.displacementMap.toJSON( meta ).uuid;
      data.displacementScale = this.displacementScale;
      data.displacementBias = this.displacementBias;

    }

    if ( this.roughnessMap && this.roughnessMap.isTexture ) data.roughnessMap = this.roughnessMap.toJSON( meta ).uuid;
    if ( this.metalnessMap && this.metalnessMap.isTexture ) data.metalnessMap = this.metalnessMap.toJSON( meta ).uuid;

    if ( this.emissiveMap && this.emissiveMap.isTexture ) data.emissiveMap = this.emissiveMap.toJSON( meta ).uuid;
    if ( this.specularMap && this.specularMap.isTexture ) data.specularMap = this.specularMap.toJSON( meta ).uuid;
    if ( this.specularIntensityMap && this.specularIntensityMap.isTexture ) data.specularIntensityMap = this.specularIntensityMap.toJSON( meta ).uuid;
    if ( this.specularColorMap && this.specularColorMap.isTexture ) data.specularColorMap = this.specularColorMap.toJSON( meta ).uuid;

    if ( this.envMap && this.envMap.isTexture ) {

      data.envMap = this.envMap.toJSON( meta ).uuid;

      if ( this.combine !== undefined ) data.combine = this.combine;

    }

    if ( this.envMapRotation !== undefined ) data.envMapRotation = this.envMapRotation.toArray();
    if ( this.envMapIntensity !== undefined ) data.envMapIntensity = this.envMapIntensity;
    if ( this.reflectivity !== undefined ) data.reflectivity = this.reflectivity;
    if ( this.refractionRatio !== undefined ) data.refractionRatio = this.refractionRatio;

    if ( this.gradientMap && this.gradientMap.isTexture ) {

      data.gradientMap = this.gradientMap.toJSON( meta ).uuid;

    }

    if ( this.transmission !== undefined ) data.transmission = this.transmission;
    if ( this.transmissionMap && this.transmissionMap.isTexture ) data.transmissionMap = this.transmissionMap.toJSON( meta ).uuid;
    if ( this.thickness !== undefined ) data.thickness = this.thickness;
    if ( this.thicknessMap && this.thicknessMap.isTexture ) data.thicknessMap = this.thicknessMap.toJSON( meta ).uuid;
    if ( this.attenuationDistance !== undefined ) data.attenuationDistance = this.attenuationDistance;
    if ( this.attenuationColor !== undefined ) data.attenuationColor = this.attenuationColor.getHex();

    if ( this.size !== undefined ) data.size = this.size;
    if ( this.sizeAttenuation !== undefined ) data.sizeAttenuation = this.sizeAttenuation;

    if ( Array.isArray( this.clippingPlanes ) && this.clippingPlanes.length > 0 ) {

      data.clippingPlanes = this.clippingPlanes.map( ( plane: Plane ) => plane.toJSON() );

    }

    // rotation (SpriteMaterial)
    if ( this.rotation !== undefined ) data.rotation = this.rotation;

    // depthPacking (MeshDepthMaterial)
    if ( this.depthPacking !== undefined ) data.depthPacking = this.depthPacking;

    if ( this.linewidth !== undefined ) data.linewidth = this.linewidth;
    if ( this.linecap !== undefined ) data.linecap = this.linecap;
    if ( this.linejoin !== undefined ) data.linejoin = this.linejoin;
    if ( this.dashSize !== undefined ) data.dashSize = this.dashSize;
    if ( this.gapSize !== undefined ) data.gapSize = this.gapSize;
    if ( this.scale !== undefined ) data.scale = this.scale;

    if ( this.wireframe !== undefined ) data.wireframe = this.wireframe;
    if ( this.wireframeLinewidth !== undefined ) data.wireframeLinewidth = this.wireframeLinewidth;
    if ( this.wireframeLinecap !== undefined ) data.wireframeLinecap = this.wireframeLinecap;
    if ( this.wireframeLinejoin !== undefined ) data.wireframeLinejoin = this.wireframeLinejoin;

    if ( this.flatShading !== undefined ) data.flatShading = this.flatShading;

    if ( this.fog !== undefined ) data.fog = this.fog;

    if ( Object.keys( this.userData ).length > 0 ) data.userData = this.userData;

    // TODO: Copied from Object3D.toJSON

    function extractFromCache( cache: Record<string, any> ): any[] {

      const values: any[] = [];

      for ( const key in cache ) {

        const data = cache[ key ];
        delete data.metadata;
        values.push( data );

      }

      return values;

    }

    if ( isRootObject ) {

      const textures = extractFromCache( ( meta as TextureSerializationMeta ).textures );
      const images = extractFromCache( ( meta as TextureSerializationMeta ).images );

      if ( textures.length > 0 ) data.textures = textures;
      if ( images.length > 0 ) data.images = images;

    }

    return data;

  }

  fromJSON( json: MaterialJSON, textures: Record<string, Texture> ): this;
  fromJSON( this: any, json: any, textures: Record<string, Texture> ): any {

    if ( json.uuid !== undefined ) this.uuid = json.uuid;
    if ( json.name !== undefined ) this.name = json.name;
    if ( json.color !== undefined && this.color !== undefined ) this.color.setHex( json.color );
    if ( json.roughness !== undefined ) this.roughness = json.roughness;
    if ( json.metalness !== undefined ) this.metalness = json.metalness;
    if ( json.sheen !== undefined ) this.sheen = json.sheen;
    if ( json.sheenColor !== undefined ) this.sheenColor = new Color().setHex( json.sheenColor );
    if ( json.sheenRoughness !== undefined ) this.sheenRoughness = json.sheenRoughness;
    if ( json.emissive !== undefined && this.emissive !== undefined ) this.emissive.setHex( json.emissive );
    if ( json.specular !== undefined && this.specular !== undefined ) this.specular.setHex( json.specular );
    if ( json.specularIntensity !== undefined ) this.specularIntensity = json.specularIntensity;
    if ( json.specularColor !== undefined && this.specularColor !== undefined ) this.specularColor.setHex( json.specularColor );
    if ( json.shininess !== undefined ) this.shininess = json.shininess;
    if ( json.clearcoat !== undefined ) this.clearcoat = json.clearcoat;
    if ( json.clearcoatRoughness !== undefined ) this.clearcoatRoughness = json.clearcoatRoughness;
    if ( json.diffuseRoughness !== undefined ) this.diffuseRoughness = json.diffuseRoughness;
    if ( json.dispersion !== undefined ) this.dispersion = json.dispersion;
    if ( json.retroreflectivity !== undefined ) this.retroreflectivity = json.retroreflectivity;
    if ( json.iridescence !== undefined ) this.iridescence = json.iridescence;
    if ( json.iridescenceIOR !== undefined ) this.iridescenceIOR = json.iridescenceIOR;
    if ( json.iridescenceThicknessMinimum !== undefined ) this.iridescenceThicknessMinimum = json.iridescenceThicknessMinimum;
    if ( json.iridescenceThicknessMaximum !== undefined ) this.iridescenceThicknessMaximum = json.iridescenceThicknessMaximum;

    if ( json.iridescenceThicknessRange !== undefined ) { // @deprecated r187

      this.iridescenceThicknessMinimum = json.iridescenceThicknessRange[ 0 ];
      this.iridescenceThicknessMaximum = json.iridescenceThicknessRange[ 1 ];

    }

    if ( json.transmission !== undefined ) this.transmission = json.transmission;
    if ( json.thickness !== undefined ) this.thickness = json.thickness;
    if ( json.attenuationDistance !== undefined ) this.attenuationDistance = json.attenuationDistance;
    if ( json.attenuationColor !== undefined && this.attenuationColor !== undefined ) this.attenuationColor.setHex( json.attenuationColor );
    if ( json.anisotropy !== undefined ) this.anisotropy = json.anisotropy;
    if ( json.anisotropyRotation !== undefined ) this.anisotropyRotation = json.anisotropyRotation;
    if ( json.fog !== undefined ) this.fog = json.fog;
    if ( json.flatShading !== undefined ) this.flatShading = json.flatShading;
    if ( json.blending !== undefined ) this.blending = json.blending;
    if ( json.combine !== undefined ) this.combine = json.combine;
    if ( json.side !== undefined ) this.side = json.side;
    if ( json.shadowSide !== undefined ) this.shadowSide = json.shadowSide;
    if ( json.opacity !== undefined ) this.opacity = json.opacity;
    if ( json.transparent !== undefined ) this.transparent = json.transparent;
    if ( json.alphaTest !== undefined ) this.alphaTest = json.alphaTest;
    if ( json.alphaHash !== undefined ) this.alphaHash = json.alphaHash;
    if ( json.depthFunc !== undefined ) this.depthFunc = json.depthFunc;
    if ( json.depthTest !== undefined ) this.depthTest = json.depthTest;
    if ( json.depthWrite !== undefined ) this.depthWrite = json.depthWrite;
    if ( json.colorWrite !== undefined ) this.colorWrite = json.colorWrite;
    if ( json.clippingPlanes !== undefined ) this.clippingPlanes = json.clippingPlanes.map( ( plane: PlaneJSON ) => new Plane().fromJSON( plane ) );
    if ( json.clipIntersection !== undefined ) this.clipIntersection = json.clipIntersection;
    if ( json.clipShadows !== undefined ) this.clipShadows = json.clipShadows;
    if ( json.depthPacking !== undefined ) this.depthPacking = json.depthPacking;
    if ( json.blendSrc !== undefined ) this.blendSrc = json.blendSrc;
    if ( json.blendDst !== undefined ) this.blendDst = json.blendDst;
    if ( json.blendEquation !== undefined ) this.blendEquation = json.blendEquation;
    if ( json.blendSrcAlpha !== undefined ) this.blendSrcAlpha = json.blendSrcAlpha;
    if ( json.blendDstAlpha !== undefined ) this.blendDstAlpha = json.blendDstAlpha;
    if ( json.blendEquationAlpha !== undefined ) this.blendEquationAlpha = json.blendEquationAlpha;
    if ( json.blendColor !== undefined && this.blendColor !== undefined ) this.blendColor.setHex( json.blendColor );
    if ( json.blendAlpha !== undefined ) this.blendAlpha = json.blendAlpha;
    if ( json.stencilWriteMask !== undefined ) this.stencilWriteMask = json.stencilWriteMask;
    if ( json.stencilFunc !== undefined ) this.stencilFunc = json.stencilFunc;
    if ( json.stencilRef !== undefined ) this.stencilRef = json.stencilRef;
    if ( json.stencilFuncMask !== undefined ) this.stencilFuncMask = json.stencilFuncMask;
    if ( json.stencilFail !== undefined ) this.stencilFail = json.stencilFail;
    if ( json.stencilZFail !== undefined ) this.stencilZFail = json.stencilZFail;
    if ( json.stencilZPass !== undefined ) this.stencilZPass = json.stencilZPass;
    if ( json.stencilWrite !== undefined ) this.stencilWrite = json.stencilWrite;

    if ( json.wireframe !== undefined ) this.wireframe = json.wireframe;
    if ( json.wireframeLinewidth !== undefined ) this.wireframeLinewidth = json.wireframeLinewidth;
    if ( json.wireframeLinecap !== undefined ) this.wireframeLinecap = json.wireframeLinecap;
    if ( json.wireframeLinejoin !== undefined ) this.wireframeLinejoin = json.wireframeLinejoin;

    if ( json.rotation !== undefined ) this.rotation = json.rotation;

    if ( json.linewidth !== undefined ) this.linewidth = json.linewidth;
    if ( json.linecap !== undefined ) this.linecap = json.linecap;
    if ( json.linejoin !== undefined ) this.linejoin = json.linejoin;
    if ( json.dashSize !== undefined ) this.dashSize = json.dashSize;
    if ( json.gapSize !== undefined ) this.gapSize = json.gapSize;
    if ( json.scale !== undefined ) this.scale = json.scale;

    if ( json.polygonOffset !== undefined ) this.polygonOffset = json.polygonOffset;
    if ( json.polygonOffsetFactor !== undefined ) this.polygonOffsetFactor = json.polygonOffsetFactor;
    if ( json.polygonOffsetUnits !== undefined ) this.polygonOffsetUnits = json.polygonOffsetUnits;

    if ( json.dithering !== undefined ) this.dithering = json.dithering;

    if ( json.alphaToCoverage !== undefined ) this.alphaToCoverage = json.alphaToCoverage;
    if ( json.premultipliedAlpha !== undefined ) this.premultipliedAlpha = json.premultipliedAlpha;
    if ( json.forceSinglePass !== undefined ) this.forceSinglePass = json.forceSinglePass;
    if ( json.allowOverride !== undefined ) this.allowOverride = json.allowOverride;

    if ( json.visible !== undefined ) this.visible = json.visible;

    if ( json.toneMapped !== undefined ) this.toneMapped = json.toneMapped;

    if ( json.userData !== undefined ) this.userData = json.userData;

    if ( json.vertexColors !== undefined ) {

      if ( typeof json.vertexColors === 'number' ) {

        this.vertexColors = json.vertexColors > 0;

      } else {

        this.vertexColors = json.vertexColors;

      }

    }

    // for PointsMaterial

    if ( json.size !== undefined ) this.size = json.size;
    if ( json.sizeAttenuation !== undefined ) this.sizeAttenuation = json.sizeAttenuation;

    // maps

    if ( json.map !== undefined ) this.map = textures[ json.map ] || null;
    if ( json.matcap !== undefined ) this.matcap = textures[ json.matcap ] || null;

    if ( json.alphaMap !== undefined ) this.alphaMap = textures[ json.alphaMap ] || null;

    if ( json.bumpMap !== undefined ) this.bumpMap = textures[ json.bumpMap ] || null;
    if ( json.bumpScale !== undefined ) this.bumpScale = json.bumpScale;

    if ( json.normalMap !== undefined ) this.normalMap = textures[ json.normalMap ] || null;
    if ( json.normalMapType !== undefined ) this.normalMapType = json.normalMapType;
    if ( json.normalScale !== undefined ) {

      let normalScale = json.normalScale;

      if ( Array.isArray( normalScale ) === false ) {

        // Blender exporter used to export a scalar. See #7459

        normalScale = [ normalScale, normalScale ];

      }

      this.normalScale = new Vector2().fromArray( normalScale );

    }

    if ( json.displacementMap !== undefined ) this.displacementMap = textures[ json.displacementMap ] || null;
    if ( json.displacementScale !== undefined ) this.displacementScale = json.displacementScale;
    if ( json.displacementBias !== undefined ) this.displacementBias = json.displacementBias;

    if ( json.roughnessMap !== undefined ) this.roughnessMap = textures[ json.roughnessMap ] || null;
    if ( json.metalnessMap !== undefined ) this.metalnessMap = textures[ json.metalnessMap ] || null;

    if ( json.emissiveMap !== undefined ) this.emissiveMap = textures[ json.emissiveMap ] || null;
    if ( json.emissiveIntensity !== undefined ) this.emissiveIntensity = json.emissiveIntensity;

    if ( json.specularMap !== undefined ) this.specularMap = textures[ json.specularMap ] || null;
    if ( json.specularIntensityMap !== undefined ) this.specularIntensityMap = textures[ json.specularIntensityMap ] || null;
    if ( json.specularColorMap !== undefined ) this.specularColorMap = textures[ json.specularColorMap ] || null;

    if ( json.envMap !== undefined ) this.envMap = textures[ json.envMap ] || null;
    if ( json.envMapRotation !== undefined ) this.envMapRotation.fromArray( json.envMapRotation );
    if ( json.envMapIntensity !== undefined ) this.envMapIntensity = json.envMapIntensity;

    if ( json.reflectivity !== undefined ) this.reflectivity = json.reflectivity;
    if ( json.refractionRatio !== undefined ) this.refractionRatio = json.refractionRatio;

    if ( json.lightMap !== undefined ) this.lightMap = textures[ json.lightMap ] || null;
    if ( json.lightMapIntensity !== undefined ) this.lightMapIntensity = json.lightMapIntensity;

    if ( json.aoMap !== undefined ) this.aoMap = textures[ json.aoMap ] || null;
    if ( json.aoMapIntensity !== undefined ) this.aoMapIntensity = json.aoMapIntensity;

    if ( json.gradientMap !== undefined ) this.gradientMap = textures[ json.gradientMap ] || null;

    if ( json.clearcoatMap !== undefined ) this.clearcoatMap = textures[ json.clearcoatMap ] || null;
    if ( json.clearcoatRoughnessMap !== undefined ) this.clearcoatRoughnessMap = textures[ json.clearcoatRoughnessMap ] || null;
    if ( json.clearcoatNormalMap !== undefined ) this.clearcoatNormalMap = textures[ json.clearcoatNormalMap ] || null;
    if ( json.clearcoatNormalScale !== undefined ) this.clearcoatNormalScale = new Vector2().fromArray( json.clearcoatNormalScale );
    if ( json.diffuseRoughnessMap !== undefined ) this.diffuseRoughnessMap = textures[ json.diffuseRoughnessMap ] || null;

    if ( json.iridescenceMap !== undefined ) this.iridescenceMap = textures[ json.iridescenceMap ] || null;
    if ( json.iridescenceThicknessMap !== undefined ) this.iridescenceThicknessMap = textures[ json.iridescenceThicknessMap ] || null;

    if ( json.transmissionMap !== undefined ) this.transmissionMap = textures[ json.transmissionMap ] || null;
    if ( json.thicknessMap !== undefined ) this.thicknessMap = textures[ json.thicknessMap ] || null;

    if ( json.anisotropyMap !== undefined ) this.anisotropyMap = textures[ json.anisotropyMap ] || null;

    if ( json.sheenColorMap !== undefined ) this.sheenColorMap = textures[ json.sheenColorMap ] || null;
    if ( json.sheenRoughnessMap !== undefined ) this.sheenRoughnessMap = textures[ json.sheenRoughnessMap ] || null;

    return this;

  }

  clone(): this {

    return new ( this.constructor as new () => this )().copy( this );

  }

  copy( source: Material ): this {

    this.name = source.name;

    this.blending = source.blending;
    this.side = source.side;
    this.vertexColors = source.vertexColors;

    this.opacity = source.opacity;
    this.transparent = source.transparent;

    this.blendSrc = source.blendSrc;
    this.blendDst = source.blendDst;
    this.blendEquation = source.blendEquation;
    this.blendSrcAlpha = source.blendSrcAlpha;
    this.blendDstAlpha = source.blendDstAlpha;
    this.blendEquationAlpha = source.blendEquationAlpha;
    this.blendColor.copy( source.blendColor );
    this.blendAlpha = source.blendAlpha;

    this.depthFunc = source.depthFunc;
    this.depthTest = source.depthTest;
    this.depthWrite = source.depthWrite;

    this.stencilWriteMask = source.stencilWriteMask;
    this.stencilFunc = source.stencilFunc;
    this.stencilRef = source.stencilRef;
    this.stencilFuncMask = source.stencilFuncMask;
    this.stencilFail = source.stencilFail;
    this.stencilZFail = source.stencilZFail;
    this.stencilZPass = source.stencilZPass;
    this.stencilWrite = source.stencilWrite;

    const srcPlanes = source.clippingPlanes;
    let dstPlanes = null;

    if ( srcPlanes !== null ) {

      const n = srcPlanes.length;
      dstPlanes = new Array( n );

      for ( let i = 0; i !== n; ++ i ) {

        dstPlanes[ i ] = srcPlanes[ i ]!.clone();

      }

    }

    this.clippingPlanes = dstPlanes;
    this.clipIntersection = source.clipIntersection;
    this.clipShadows = source.clipShadows;

    this.shadowSide = source.shadowSide;

    this.colorWrite = source.colorWrite;

    this.precision = source.precision;

    this.polygonOffset = source.polygonOffset;
    this.polygonOffsetFactor = source.polygonOffsetFactor;
    this.polygonOffsetUnits = source.polygonOffsetUnits;

    this.dithering = source.dithering;

    this.alphaTest = source.alphaTest;
    this.alphaHash = source.alphaHash;
    this.alphaToCoverage = source.alphaToCoverage;
    this.premultipliedAlpha = source.premultipliedAlpha;
    this.forceSinglePass = source.forceSinglePass;
    this.allowOverride = source.allowOverride;

    this.visible = source.visible;

    this.toneMapped = source.toneMapped;

    this.userData = JSON.parse( JSON.stringify( source.userData ) );

    return this;

  }

  dispose(): void {

    /**
     * Fires when the material has been disposed of.
     *
     * @event Material#dispose
     */
    ( this as EventDispatcher<MaterialEventMap> ).dispatchEvent( { type: 'dispose' } );

  }

  set needsUpdate( value: boolean ) {

    if ( value === true ) this.version ++;

  }

}

// three's default `customProgramCacheKey` is the source text of the base `onBeforeCompile`; keep that text under any transpilation.
Object.defineProperty( Material.prototype.onBeforeCompile, 'toString', { value: () => 'onBeforeCompile( /* shaderobject, renderer */ ) {}' } );
