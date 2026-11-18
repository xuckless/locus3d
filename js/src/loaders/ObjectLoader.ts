// Loads a JSON file (or parses a JSON object) of a scene graph and everything it refers to (geometries, materials, textures, images,
// shapes, skeletons, animations); behaviour-identical to three.js ObjectLoader (r187).
// Translated from three.js r187 src/loaders/ObjectLoader.js

/* eslint-disable @typescript-eslint/no-explicit-any -- the JSON this loader reads is dynamic data whose fields three tests one by one; `object` is any class of the scene graph */
import {
  UVMapping,
  CubeReflectionMapping,
  CubeRefractionMapping,
  EquirectangularReflectionMapping,
  EquirectangularRefractionMapping,
  RepeatWrapping,
  ClampToEdgeWrapping,
  MirroredRepeatWrapping,
  NearestFilter,
  NearestMipmapNearestFilter,
  NearestMipmapLinearFilter,
  LinearFilter,
  LinearMipmapNearestFilter,
  LinearMipmapLinearFilter,
} from '../constants.ts';
import { InstancedBufferAttribute } from '../core/InstancedBufferAttribute.ts';
import { Color } from '../math/Color.ts';
import { Vector3 } from '../math/Vector3.ts';
import { Object3D } from '../core/Object3D.ts';
import { Group } from '../objects/Group.ts';
import { InstancedMesh } from '../objects/InstancedMesh.ts';
import { BatchedMesh } from '../objects/BatchedMesh.ts';
import { Sprite } from '../objects/Sprite.ts';
import { Points } from '../objects/Points.ts';
import { Line } from '../objects/Line.ts';
import { LineLoop } from '../objects/LineLoop.ts';
import { LineSegments } from '../objects/LineSegments.ts';
import { LOD } from '../objects/LOD.ts';
import { Mesh } from '../objects/Mesh.ts';
import { SkinnedMesh } from '../objects/SkinnedMesh.ts';
import { Bone } from '../objects/Bone.ts';
import { Skeleton } from '../objects/Skeleton.ts';
import { Shape } from '../extras/core/Shape.ts';
import { Fog } from '../scenes/Fog.ts';
import { FogExp2 } from '../scenes/FogExp2.ts';
import { HemisphereLight } from '../lights/HemisphereLight.ts';
import { SpotLight } from '../lights/SpotLight.ts';
import { PointLight } from '../lights/PointLight.ts';
import { DirectionalLight } from '../lights/DirectionalLight.ts';
import { AmbientLight } from '../lights/AmbientLight.ts';
import { RectAreaLight } from '../lights/RectAreaLight.ts';
import { LightProbe } from '../lights/LightProbe.ts';
import { OrthographicCamera } from '../cameras/OrthographicCamera.ts';
import { PerspectiveCamera } from '../cameras/PerspectiveCamera.ts';
import { Scene } from '../scenes/Scene.ts';
import { CubeTexture } from '../textures/CubeTexture.ts';
import { Texture } from '../textures/Texture.ts';
import { TextureSource } from '../textures/TextureSource.ts';
import { DataTexture } from '../textures/DataTexture.ts';
import { ImageLoader } from './ImageLoader.ts';
import { LoadingManager } from './LoadingManager.ts';
import { AnimationClip } from '../animation/AnimationClip.ts';
import { MaterialLoader } from './MaterialLoader.ts';
import { LoaderUtils } from './LoaderUtils.ts';
import { BufferGeometryLoader } from './BufferGeometryLoader.ts';
import { Loader } from './Loader.ts';
import { FileLoader } from './FileLoader.ts';
import * as Geometries from '../geometries/Geometries.ts';
import { getTypedArray, error, warn } from '../utils.ts';
import { Box3 } from '../math/Box3.ts';
import { Sphere } from '../math/Sphere.ts';
import { SphericalHarmonics3 } from '../math/SphericalHarmonics3.ts';
import type { BufferGeometry } from '../core/BufferGeometry.ts';
import type { InstancedBufferGeometry } from '../core/InstancedBufferGeometry.ts';
import type { Material } from '../materials/Material.ts';
import type { GeometryClassLike } from './LoaderInterfaces.ts';

const _customGeometries: Record<string, GeometryClassLike> = {};

export class ObjectLoader extends Loader<Object3D> {

  constructor( manager?: LoadingManager ) {

    super( manager );

  }

  override load( url: string, onLoad?: ( data: Object3D ) => void, onProgress?: ( event: ProgressEvent ) => void, onError?: ( err: unknown ) => void ): void {

    const scope = this;

    const path = ( this.path === '' ) ? LoaderUtils.extractUrlBase( url ) : this.path;
    this.resourcePath = this.resourcePath || path;

    const loader = new FileLoader<string>( this.manager );
    loader.setPriority( this.priority );
    loader.setCache( this.cache );
    loader.setPath( this.path );
    loader.setRequestHeader( this.requestHeader );
    loader.setWithCredentials( this.withCredentials );
    loader.load( url, function ( text ) {

      let json: any = null;

      try {

        json = JSON.parse( text );

      } catch ( e: any ) {

        if ( onError !== undefined ) onError( e );

        error( 'ObjectLoader: Can\'t parse ' + url + '.', e.message );

        return;

      }

      const metadata = json.metadata;

      if ( metadata === undefined || metadata.type === undefined || metadata.type.toLowerCase() === 'geometry' ) {

        if ( onError !== undefined ) onError( new Error( 'THREE.ObjectLoader: Can\'t load ' + url ) );

        error( 'ObjectLoader: Can\'t load ' + url );
        return;

      }

      scope.parse( json, onLoad );

    }, onProgress, onError );

  }

  override async loadAsync( url: string, onProgress?: ( event: ProgressEvent ) => void ): Promise<Object3D> {

    const scope = this;

    const path = ( this.path === '' ) ? LoaderUtils.extractUrlBase( url ) : this.path;
    this.resourcePath = this.resourcePath || path;

    const loader = new FileLoader<string>( this.manager );
    loader.setPriority( this.priority );
    loader.setCache( this.cache );
    loader.setPath( this.path );
    loader.setRequestHeader( this.requestHeader );
    loader.setWithCredentials( this.withCredentials );

    const text = await loader.loadAsync( url, onProgress );

    let json: any;

    try {

      json = JSON.parse( text );

    } catch ( e: any ) {

      throw new Error( 'THREE.ObjectLoader: Can\'t parse ' + url + '. ' + e.message );

    }

    const metadata = json.metadata;

    if ( metadata === undefined || metadata.type === undefined || metadata.type.toLowerCase() === 'geometry' ) {

      throw new Error( 'THREE.ObjectLoader: Can\'t load ' + url );

    }

    return await scope.parseAsync( json );

  }

  /**
   * Parses a scene graph JSON object (what `Object3D.toJSON` produces). With images still loading, `onLoad` is called once they have all
   * loaded; the returned object is complete apart from them.
   */
  override parse( json: unknown, onLoad?: ( object: Object3D ) => void ): Object3D {

    const data = json as any;

    const animations = this.parseAnimations( data.animations );
    const shapes = this.parseShapes( data.shapes );
    const geometries = this.parseGeometries( data.geometries, shapes );

    const images = this.parseImages( data.images, function () {

      if ( onLoad !== undefined ) onLoad( object );

    } );

    const textures = this.parseTextures( data.textures, images );
    const materials = this.parseMaterials( data.materials, textures );

    const object = this.parseObject( data.object, geometries, materials, textures, animations );
    const skeletons = this.parseSkeletons( data.skeletons, object );

    this.bindSkeletons( object, skeletons );
    this.bindLightTargets( object );

    //

    if ( onLoad !== undefined ) {

      let hasImages = false;

      for ( const uuid in images ) {

        if ( images[ uuid ]!.data instanceof HTMLImageElement ) {

          hasImages = true;
          break;

        }

      }

      if ( hasImages === false ) onLoad( object );

    }

    return object;

  }

  /** The same as `parse`, with the images (and everything depending on them) awaited. */
  async parseAsync( json: unknown ): Promise<Object3D> {

    const data = json as any;

    const animations = this.parseAnimations( data.animations );
    const shapes = this.parseShapes( data.shapes );
    const geometries = this.parseGeometries( data.geometries, shapes );

    const images = await this.parseImagesAsync( data.images );

    const textures = this.parseTextures( data.textures, images );
    const materials = this.parseMaterials( data.materials, textures );

    const object = this.parseObject( data.object, geometries, materials, textures, animations );
    const skeletons = this.parseSkeletons( data.skeletons, object );

    this.bindSkeletons( object, skeletons );
    this.bindLightTargets( object );

    return object;

  }

  /** Registers a geometry class for a type name, so `parseGeometries` can restore it with `fromJSON`. */
  static registerGeometry( type: string, geometryClass: GeometryClassLike ): void {

    _customGeometries[ type ] = geometryClass;

  }

  // internals

  parseShapes( json?: unknown[] ): { [ key: string ]: Shape } {

    const shapes: { [ key: string ]: Shape } = {};

    if ( json !== undefined ) {

      for ( let i = 0, l = json.length; i < l; i ++ ) {

        const shape = new Shape().fromJSON( json[ i ] as any );

        shapes[ shape.uuid ] = shape;

      }

    }

    return shapes;

  }

  parseSkeletons( json: unknown[] | undefined, object: Object3D ): { [ key: string ]: Skeleton } {

    const skeletons: { [ key: string ]: Skeleton } = {};
    const bones: { [ key: string ]: Bone } = {};

    // generate bone lookup table

    object.traverse( function ( child ) {

      if ( ( child as Bone ).isBone ) bones[ child.uuid ] = child as Bone;

    } );

    // create skeletons

    if ( json !== undefined ) {

      for ( let i = 0, l = json.length; i < l; i ++ ) {

        // three chains `new Skeleton().fromJSON( ... )`; ours is typed void (as @types/three declares it), the runtime still returns the skeleton
        const skeleton = new Skeleton();
        skeleton.fromJSON( json[ i ] as any, bones );

        skeletons[ skeleton.uuid ] = skeleton;

      }

    }

    return skeletons;

  }

  parseGeometries( json: unknown, shapes?: { [ key: string ]: Shape } ): { [ key: string ]: InstancedBufferGeometry | BufferGeometry } {

    const geometries: { [ key: string ]: InstancedBufferGeometry | BufferGeometry } = {};

    if ( json !== undefined ) {

      const bufferGeometryLoader = new BufferGeometryLoader();

      for ( let i = 0, l = ( json as any[] ).length; i < l; i ++ ) {

        let geometry: any;
        const data = ( json as any[] )[ i ];

        switch ( data.type ) {

          case 'BufferGeometry':
          case 'InstancedBufferGeometry':

            geometry = bufferGeometryLoader.parse( data );
            break;

          default:

            if ( data.type in Geometries ) {

              geometry = ( Geometries as unknown as Record<string, GeometryClassLike> )[ data.type ]!.fromJSON( data, shapes );

            } else if ( data.type in _customGeometries ) {

              geometry = _customGeometries[ data.type ]!.fromJSON( data, shapes );

            } else {

              warn( `ObjectLoader: Unknown geometry type "${ data.type }". Use .registerGeometry() before starting the deserialization process.` );

            }

        }

        geometry.uuid = data.uuid;

        if ( data.name !== undefined ) geometry.name = data.name;
        if ( data.userData !== undefined ) geometry.userData = data.userData;

        geometries[ data.uuid ] = geometry;

      }

    }

    return geometries;

  }

  parseMaterials( json: unknown, textures: { [ key: string ]: Texture } ): { [ key: string ]: Material } {

    const cache: { [ key: string ]: Material } = {}; // MultiMaterial
    const materials: { [ key: string ]: Material } = {};

    if ( json !== undefined ) {

      const loader = new MaterialLoader();
      loader.setTextures( textures );

      for ( let i = 0, l = ( json as any[] ).length; i < l; i ++ ) {

        const data = ( json as any[] )[ i ];

        if ( cache[ data.uuid ] === undefined ) {

          cache[ data.uuid ] = loader.parse( data );

        }

        materials[ data.uuid ] = cache[ data.uuid ]!;

      }

    }

    return materials;

  }

  parseAnimations( json: unknown ): { [ key: string ]: AnimationClip } {

    const animations: { [ key: string ]: AnimationClip } = {};

    if ( json !== undefined ) {

      for ( let i = 0; i < ( json as any[] ).length; i ++ ) {

        const data = ( json as any[] )[ i ];

        const clip = AnimationClip.parse( data );

        animations[ clip.uuid ] = clip;

      }

    }

    return animations;

  }

  parseImages( json: unknown, onLoad?: () => void ): { [ key: string ]: TextureSource<any> } {

    const scope = this;
    const images: { [ key: string ]: TextureSource<any> } = {};

    let loader: ImageLoader;

    function loadImage( url: string ): HTMLImageElement {

      url = scope.manager.resolveURL( url );

      scope.manager.itemStart( url );

      return loader.load( url, function () {

        scope.manager.itemEnd( url );

      }, undefined, function () {

        scope.manager.itemError( url );
        scope.manager.itemEnd( url );

      } );

    }

    function deserializeImage( image: any ): HTMLImageElement | { data: ArrayLike<number>; width: number; height: number } | null {

      if ( typeof image === 'string' ) {

        const url = image;

        const path = /^(\/\/)|([a-z]+:(\/\/)?)/i.test( url ) ? url : scope.resourcePath + url;

        return loadImage( path );

      } else {

        if ( image.data ) {

          return {
            data: getTypedArray( image.type, image.data ),
            width: image.width,
            height: image.height,
          };

        } else {

          return null;

        }

      }

    }

    if ( json !== undefined && ( json as any[] ).length > 0 ) {

      const manager = new LoadingManager( onLoad );

      loader = new ImageLoader( manager );
      loader.setPriority( this.priority );
      loader.setCache( this.cache );
      loader.setCrossOrigin( this.crossOrigin );

      for ( let i = 0, il = ( json as any[] ).length; i < il; i ++ ) {

        const image = ( json as any[] )[ i ];
        const url = image.url;

        if ( Array.isArray( url ) ) {

          // load array of images e.g CubeTexture

          const imageArray: any[] = [];

          for ( let j = 0, jl = url.length; j < jl; j ++ ) {

            const currentUrl = url[ j ];

            const deserializedImage = deserializeImage( currentUrl );

            if ( deserializedImage !== null ) {

              if ( deserializedImage instanceof HTMLImageElement ) {

                imageArray.push( deserializedImage );

              } else {

                // special case: handle array of data textures for cube textures

                imageArray.push( new DataTexture( deserializedImage.data as any, deserializedImage.width, deserializedImage.height ) );

              }

            }

          }

          images[ image.uuid ] = new TextureSource( imageArray );

        } else {

          // load single image

          const deserializedImage = deserializeImage( image.url );
          images[ image.uuid ] = new TextureSource( deserializedImage );

        }

      }

    }

    return images;

  }

  async parseImagesAsync( json: unknown ): Promise<{ [ key: string ]: TextureSource<any> }> {

    const scope = this;
    const images: { [ key: string ]: TextureSource<any> } = {};

    let loader: ImageLoader;

    async function deserializeImage( image: any ): Promise<HTMLImageElement | { data: ArrayLike<number>; width: number; height: number } | null> {

      if ( typeof image === 'string' ) {

        const url = image;

        const path = /^(\/\/)|([a-z]+:(\/\/)?)/i.test( url ) ? url : scope.resourcePath + url;

        return await loader.loadAsync( path );

      } else {

        if ( image.data ) {

          return {
            data: getTypedArray( image.type, image.data ),
            width: image.width,
            height: image.height,
          };

        } else {

          return null;

        }

      }

    }

    if ( json !== undefined && ( json as any[] ).length > 0 ) {

      loader = new ImageLoader( this.manager );
      loader.setPriority( this.priority );
      loader.setCache( this.cache );
      loader.setCrossOrigin( this.crossOrigin );

      for ( let i = 0, il = ( json as any[] ).length; i < il; i ++ ) {

        const image = ( json as any[] )[ i ];
        const url = image.url;

        if ( Array.isArray( url ) ) {

          // load array of images e.g CubeTexture

          const imageArray: any[] = [];

          for ( let j = 0, jl = url.length; j < jl; j ++ ) {

            const currentUrl = url[ j ];

            const deserializedImage = await deserializeImage( currentUrl );

            if ( deserializedImage !== null ) {

              if ( deserializedImage instanceof HTMLImageElement ) {

                imageArray.push( deserializedImage );

              } else {

                // special case: handle array of data textures for cube textures

                imageArray.push( new DataTexture( deserializedImage.data as any, deserializedImage.width, deserializedImage.height ) );

              }

            }

          }

          images[ image.uuid ] = new TextureSource( imageArray );

        } else {

          // load single image

          const deserializedImage = await deserializeImage( image.url );
          images[ image.uuid ] = new TextureSource( deserializedImage );

        }

      }

    }

    return images;

  }

  parseTextures( json: unknown, images: { [ key: string ]: TextureSource<any> } ): { [ key: string ]: Texture } {

    function parseConstant( value: unknown, type: Record<string, number> ): number {

      if ( typeof value === 'number' ) return value;

      warn( 'ObjectLoader.parseTexture: Constant should be in numeric form.', value );

      return type[ value as string ]!;

    }

    const textures: { [ key: string ]: Texture } = {};

    if ( json !== undefined ) {

      for ( let i = 0, l = ( json as any[] ).length; i < l; i ++ ) {

        const data = ( json as any[] )[ i ];

        if ( data.image === undefined ) {

          warn( 'ObjectLoader: No "image" specified for', data.uuid );

        }

        if ( images[ data.image ] === undefined ) {

          warn( 'ObjectLoader: Undefined image', data.image );

        }

        const source = images[ data.image ]!;
        const image = source.data;

        let texture: any;

        if ( Array.isArray( image ) ) {

          texture = new CubeTexture();

          if ( image.length === 6 ) texture.needsUpdate = true;

        } else {

          if ( image && image.data ) {

            texture = new DataTexture();

          } else {

            texture = new Texture();

          }

          if ( image ) texture.needsUpdate = true; // textures can have undefined image data

        }

        texture.source = source;

        texture.uuid = data.uuid;

        if ( data.name !== undefined ) texture.name = data.name;

        if ( data.mapping !== undefined ) texture.mapping = parseConstant( data.mapping, TEXTURE_MAPPING );
        if ( data.channel !== undefined ) texture.channel = data.channel;

        if ( data.offset !== undefined ) texture.offset.fromArray( data.offset );
        if ( data.repeat !== undefined ) texture.repeat.fromArray( data.repeat );
        if ( data.center !== undefined ) texture.center.fromArray( data.center );
        if ( data.rotation !== undefined ) texture.rotation = data.rotation;

        if ( data.wrap !== undefined ) {

          texture.wrapS = parseConstant( data.wrap[ 0 ], TEXTURE_WRAPPING );
          texture.wrapT = parseConstant( data.wrap[ 1 ], TEXTURE_WRAPPING );

        }

        if ( data.format !== undefined ) texture.format = data.format;
        if ( data.internalFormat !== undefined ) texture.internalFormat = data.internalFormat;
        if ( data.type !== undefined ) texture.type = data.type;
        if ( data.colorSpace !== undefined ) texture.colorSpace = data.colorSpace;

        if ( data.minFilter !== undefined ) texture.minFilter = parseConstant( data.minFilter, TEXTURE_FILTER );
        if ( data.magFilter !== undefined ) texture.magFilter = parseConstant( data.magFilter, TEXTURE_FILTER );
        if ( data.anisotropy !== undefined ) texture.anisotropy = data.anisotropy;

        if ( data.flipY !== undefined ) texture.flipY = data.flipY;

        if ( data.generateMipmaps !== undefined ) texture.generateMipmaps = data.generateMipmaps;
        if ( data.mipmapsAutoUpdate !== undefined ) texture.mipmapsAutoUpdate = data.mipmapsAutoUpdate;
        if ( data.premultiplyAlpha !== undefined ) texture.premultiplyAlpha = data.premultiplyAlpha;
        if ( data.unpackAlignment !== undefined ) texture.unpackAlignment = data.unpackAlignment;
        if ( data.compareFunction !== undefined ) texture.compareFunction = data.compareFunction;
        if ( data.normalized !== undefined ) texture.normalized = data.normalized;

        if ( data.userData !== undefined ) texture.userData = data.userData;

        textures[ data.uuid ] = texture;

      }

    }

    return textures;

  }

  // @types/three declares only (data, geometries, materials, animations) for this method, which leaves `textures` out; three's order is the first signature.
  parseObject( data: unknown, geometries?: { [ key: string ]: InstancedBufferGeometry | BufferGeometry }, materials?: { [ key: string ]: Material }, textures?: { [ key: string ]: Texture }, animations?: { [ key: string ]: AnimationClip } ): Object3D;
  parseObject( data: unknown, geometries: { [ key: string ]: InstancedBufferGeometry | BufferGeometry }, materials: { [ key: string ]: Material }, animations: { [ key: string ]: AnimationClip } ): Object3D;
  parseObject( data: any, geometries: any, materials: any, textures?: any, animations?: any ): Object3D {

    let object: any;

    function getGeometry( name: string ): any {

      if ( geometries[ name ] === undefined ) {

        warn( 'ObjectLoader: Undefined geometry', name );

      }

      return geometries[ name ];

    }

    function getMaterial( name: string | string[] | undefined ): any {

      if ( name === undefined ) return undefined;

      if ( Array.isArray( name ) ) {

        const array: any[] = [];

        for ( let i = 0, l = name.length; i < l; i ++ ) {

          const uuid = name[ i ]!;

          if ( materials[ uuid ] === undefined ) {

            warn( 'ObjectLoader: Undefined material', uuid );

          }

          array.push( materials[ uuid ] );

        }

        return array;

      }

      if ( materials[ name ] === undefined ) {

        warn( 'ObjectLoader: Undefined material', name );

      }

      return materials[ name ];

    }

    function getTexture( uuid: string ): any {

      if ( textures[ uuid ] === undefined ) {

        warn( 'ObjectLoader: Undefined texture', uuid );

      }

      return textures[ uuid ];

    }

    let geometry: any, material: any;

    switch ( data.type ) {

      case 'Scene':

        object = new Scene();

        if ( data.background !== undefined ) {

          if ( Number.isInteger( data.background ) ) {

            object.background = new Color( data.background );

          } else {

            object.background = getTexture( data.background );

          }

        }

        if ( data.environment !== undefined ) {

          object.environment = getTexture( data.environment );

        }

        if ( data.fog !== undefined ) {

          if ( data.fog.type === 'Fog' ) {

            object.fog = new Fog( data.fog.color, data.fog.near, data.fog.far );

          } else if ( data.fog.type === 'FogExp2' ) {

            object.fog = new FogExp2( data.fog.color, data.fog.density );

          }

          if ( data.fog.name !== '' ) {

            object.fog.name = data.fog.name;

          }

        }

        if ( data.backgroundBlurriness !== undefined ) object.backgroundBlurriness = data.backgroundBlurriness;
        if ( data.backgroundIntensity !== undefined ) object.backgroundIntensity = data.backgroundIntensity;
        if ( data.backgroundRotation !== undefined ) object.backgroundRotation.fromArray( data.backgroundRotation );

        if ( data.environmentIntensity !== undefined ) object.environmentIntensity = data.environmentIntensity;
        if ( data.environmentRotation !== undefined ) object.environmentRotation.fromArray( data.environmentRotation );

        break;

      case 'PerspectiveCamera':

        object = new PerspectiveCamera( data.fov, data.aspect, data.near, data.far );

        if ( data.focus !== undefined ) object.focus = data.focus;
        if ( data.zoom !== undefined ) object.zoom = data.zoom;
        if ( data.filmGauge !== undefined ) object.filmGauge = data.filmGauge;
        if ( data.filmOffset !== undefined ) object.filmOffset = data.filmOffset;
        if ( data.view !== undefined ) object.view = Object.assign( {}, data.view );

        break;

      case 'OrthographicCamera':

        object = new OrthographicCamera( data.left, data.right, data.top, data.bottom, data.near, data.far );

        if ( data.zoom !== undefined ) object.zoom = data.zoom;
        if ( data.view !== undefined ) object.view = Object.assign( {}, data.view );

        break;

      case 'AmbientLight':

        object = new AmbientLight( data.color, data.intensity );

        break;

      case 'DirectionalLight':

        object = new DirectionalLight( data.color, data.intensity );
        object.target = data.target || '';

        break;

      case 'PointLight':

        object = new PointLight( data.color, data.intensity, data.distance, data.decay );

        break;

      case 'RectAreaLight':

        object = new RectAreaLight( data.color, data.intensity, data.width, data.height );

        break;

      case 'SpotLight':

        object = new SpotLight( data.color, data.intensity, data.distance, data.angle, data.penumbra, data.decay );
        object.target = data.target || '';

        if ( data.map !== undefined ) object.map = getTexture( data.map );

        break;

      case 'HemisphereLight':

        object = new HemisphereLight( data.color, data.groundColor, data.intensity );

        break;

      case 'LightProbe': {

        const sh = new SphericalHarmonics3().fromArray( data.sh );

        object = new LightProbe( sh, data.intensity );

        break;

      }

      case 'SkinnedMesh':

        geometry = getGeometry( data.geometry );
        material = getMaterial( data.material );

        object = new SkinnedMesh( geometry, material );

        if ( data.bindMode !== undefined ) object.bindMode = data.bindMode;
        if ( data.bindMatrix !== undefined ) object.bindMatrix.fromArray( data.bindMatrix );
        if ( data.skeleton !== undefined ) object.skeleton = data.skeleton;

        break;

      case 'Mesh':

        geometry = getGeometry( data.geometry );
        material = getMaterial( data.material );

        object = new Mesh( geometry, material );

        break;

      case 'InstancedMesh': {

        geometry = getGeometry( data.geometry );
        material = getMaterial( data.material );
        const count = data.count;
        const instanceMatrix = data.instanceMatrix;
        const instanceColor = data.instanceColor;

        object = new InstancedMesh( geometry, material, count );
        object.instanceMatrix = new InstancedBufferAttribute( new Float32Array( instanceMatrix.array ), 16 );
        if ( instanceColor !== undefined ) object.instanceColor = new InstancedBufferAttribute( new Float32Array( instanceColor.array ), instanceColor.itemSize );

        break;

      }

      case 'BatchedMesh':

        geometry = getGeometry( data.geometry );
        material = getMaterial( data.material );

        object = new BatchedMesh( data.maxInstanceCount, data.maxVertexCount, data.maxIndexCount, material );
        object.geometry = geometry;
        object.perObjectFrustumCulled = data.perObjectFrustumCulled;
        object.sortObjects = data.sortObjects;

        object._drawRanges = data.drawRanges;
        object._reservedRanges = data.reservedRanges;

        object._geometryInfo = data.geometryInfo.map( ( info: any ) => {

          let box = null;
          let sphere = null;
          if ( info.boundingBox !== undefined ) {

            box = new Box3().fromJSON( info.boundingBox );

          }

          if ( info.boundingSphere !== undefined ) {

            sphere = new Sphere().fromJSON( info.boundingSphere );

          }

          return {
            ...info,
            boundingBox: box,
            boundingSphere: sphere,
          };

        } );

        object._instanceInfo = data.instanceInfo;

        object._availableInstanceIds = data.availableInstanceIds;
        object._availableGeometryIds = data.availableGeometryIds;

        object._nextIndexStart = data.nextIndexStart;
        object._nextVertexStart = data.nextVertexStart;
        object._geometryCount = data.geometryCount;

        object._maxInstanceCount = data.maxInstanceCount;
        object._maxVertexCount = data.maxVertexCount;
        object._maxIndexCount = data.maxIndexCount;

        object._geometryInitialized = data.geometryInitialized;

        object._matricesTexture = getTexture( data.matricesTexture.uuid );
        object._indirectTexture = getTexture( data.indirectTexture.uuid );

        if ( data.colorsTexture !== undefined ) {

          object._colorsTexture = getTexture( data.colorsTexture.uuid );

        }

        if ( data.boundingSphere !== undefined ) {

          object.boundingSphere = new Sphere().fromJSON( data.boundingSphere );

        }

        if ( data.boundingBox !== undefined ) {

          object.boundingBox = new Box3().fromJSON( data.boundingBox );

        }

        break;

      case 'LOD':

        object = new LOD();

        break;

      case 'Line':

        object = new Line( getGeometry( data.geometry ), getMaterial( data.material ) );

        break;

      case 'LineLoop':

        object = new LineLoop( getGeometry( data.geometry ), getMaterial( data.material ) );

        break;

      case 'LineSegments':

        object = new LineSegments( getGeometry( data.geometry ), getMaterial( data.material ) );

        break;

      case 'PointCloud':
      case 'Points':

        object = new Points( getGeometry( data.geometry ), getMaterial( data.material ) );

        break;

      case 'Sprite':

        object = new Sprite( getMaterial( data.material ) );

        if ( data.center !== undefined ) object.center.fromArray( data.center );

        break;

      case 'Group':

        object = new Group();

        break;

      case 'Bone':

        object = new Bone();

        break;

      default:

        object = new Object3D();

    }

    object.uuid = data.uuid;

    if ( data.name !== undefined ) object.name = data.name;
    if ( data.pivot !== undefined ) object.pivot = new Vector3().fromArray( data.pivot );

    if ( data.matrix !== undefined ) {

      object.matrix.fromArray( data.matrix );

      if ( data.matrixAutoUpdate !== undefined ) object.matrixAutoUpdate = data.matrixAutoUpdate;
      if ( object.matrixAutoUpdate ) {

        object.matrix.decompose( object.position, object.quaternion, object.scale );

        if ( object.pivot !== null ) object.position.copy( object.pivot ).applyMatrix4( object.matrix ).sub( object.pivot );

      }

    } else {

      if ( data.position !== undefined ) object.position.fromArray( data.position );
      if ( data.rotation !== undefined ) object.rotation.fromArray( data.rotation );
      if ( data.quaternion !== undefined ) object.quaternion.fromArray( data.quaternion );
      if ( data.scale !== undefined ) object.scale.fromArray( data.scale );

    }

    if ( data.up !== undefined ) object.up.fromArray( data.up );

    if ( data.morphTargetDictionary !== undefined ) object.morphTargetDictionary = Object.assign( {}, data.morphTargetDictionary );
    if ( data.morphTargetInfluences !== undefined ) object.morphTargetInfluences = data.morphTargetInfluences.slice();

    if ( data.castShadow !== undefined ) object.castShadow = data.castShadow;
    if ( data.receiveShadow !== undefined ) object.receiveShadow = data.receiveShadow;

    if ( data.shadow ) {

      if ( data.shadow.intensity !== undefined ) object.shadow.intensity = data.shadow.intensity;
      if ( data.shadow.bias !== undefined ) object.shadow.bias = data.shadow.bias;
      if ( data.shadow.normalBias !== undefined ) object.shadow.normalBias = data.shadow.normalBias;
      if ( data.shadow.radius !== undefined ) object.shadow.radius = data.shadow.radius;
      if ( data.shadow.blurSamples !== undefined ) object.shadow.blurSamples = data.shadow.blurSamples;
      if ( data.shadow.focus !== undefined ) object.shadow.focus = data.shadow.focus;
      if ( data.shadow.aspect !== undefined ) object.shadow.aspect = data.shadow.aspect;
      if ( data.shadow.mapSize !== undefined ) object.shadow.mapSize.fromArray( data.shadow.mapSize );
      if ( data.shadow.mapType !== undefined ) object.shadow.mapType = data.shadow.mapType;
      if ( data.shadow.camera !== undefined ) object.shadow.camera = this.parseObject( data.shadow.camera );

    }

    if ( data.visible !== undefined ) object.visible = data.visible;
    if ( data.frustumCulled !== undefined ) object.frustumCulled = data.frustumCulled;
    if ( data.renderOrder !== undefined ) object.renderOrder = data.renderOrder;
    if ( data.static !== undefined ) object.static = data.static;
    if ( data.userData !== undefined ) object.userData = data.userData;
    if ( data.layers !== undefined ) object.layers.mask = data.layers;

    if ( data.children !== undefined ) {

      const children = data.children;

      for ( let i = 0; i < children.length; i ++ ) {

        object.add( this.parseObject( children[ i ], geometries, materials, textures, animations ) );

      }

    }

    if ( data.animations !== undefined ) {

      const objectAnimations = data.animations;

      for ( let i = 0; i < objectAnimations.length; i ++ ) {

        const uuid = objectAnimations[ i ];

        object.animations.push( animations[ uuid ] );

      }

    }

    if ( data.type === 'LOD' ) {

      if ( data.autoUpdate !== undefined ) object.autoUpdate = data.autoUpdate;

      const levels = data.levels;

      for ( let l = 0; l < levels.length; l ++ ) {

        const level = levels[ l ];
        const child = object.getObjectByProperty( 'uuid', level.object );

        if ( child !== undefined ) {

          object.addLevel( child, level.distance, level.hysteresis );

        }

      }

    }

    return object;

  }

  /** Binds every SkinnedMesh below `object` to the skeleton its JSON named by uuid. */
  bindSkeletons( object: Object3D, skeletons: { [ key: string ]: Skeleton } ): void {

    if ( Object.keys( skeletons ).length === 0 ) return;

    object.traverse( function ( child: any ) {

      if ( child.isSkinnedMesh === true && child.skeleton !== undefined ) {

        const skeleton = skeletons[ child.skeleton ];

        if ( skeleton === undefined ) {

          warn( 'ObjectLoader: No skeleton found with UUID:', child.skeleton );

        } else {

          child.bind( skeleton, child.bindMatrix );

        }

      }

    } );

  }

  /** Replaces the target uuid of every DirectionalLight and SpotLight below `object` with the object of that uuid (or a new Object3D). */
  bindLightTargets( object: Object3D ): void {

    object.traverse( function ( child: any ) {

      if ( child.isDirectionalLight || child.isSpotLight ) {

        const uuid = child.target;

        const target = object.getObjectByProperty( 'uuid', uuid );

        if ( target !== undefined ) {

          child.target = target;

        } else {

          child.target = new Object3D();

        }

      }

    } );

  }

}

const TEXTURE_MAPPING: Record<string, number> = {
  UVMapping: UVMapping,
  CubeReflectionMapping: CubeReflectionMapping,
  CubeRefractionMapping: CubeRefractionMapping,
  EquirectangularReflectionMapping: EquirectangularReflectionMapping,
  EquirectangularRefractionMapping: EquirectangularRefractionMapping,
};

const TEXTURE_WRAPPING: Record<string, number> = {
  RepeatWrapping: RepeatWrapping,
  ClampToEdgeWrapping: ClampToEdgeWrapping,
  MirroredRepeatWrapping: MirroredRepeatWrapping,
};

const TEXTURE_FILTER: Record<string, number> = {
  NearestFilter: NearestFilter,
  NearestMipmapNearestFilter: NearestMipmapNearestFilter,
  NearestMipmapLinearFilter: NearestMipmapLinearFilter,
  LinearFilter: LinearFilter,
  LinearMipmapNearestFilter: LinearMipmapNearestFilter,
  LinearMipmapLinearFilter: LinearMipmapLinearFilter,
};
