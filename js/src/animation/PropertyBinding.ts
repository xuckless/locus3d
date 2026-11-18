// A reference to one animated property in the scene graph (track-name parsing, node lookup, getter/setter tables); behaviour-identical to three.js PropertyBinding.
// Translated from three.js r187 src/animation/PropertyBinding.js

import { warn, error } from '../utils.ts';
import type { AnimationObjectGroupLike, AnimatedNodeLike, BindingBuffer } from './AnimationInterfaces.ts';
import type { Object3D } from '../core/Object3D.ts';
import type { Skeleton } from '../objects/Skeleton.ts';

// Characters [].:/ are reserved for track binding syntax.
const _RESERVED_CHARS_RE = '\\[\\]\\.:\\/';
const _reservedRe = new RegExp( '[' + _RESERVED_CHARS_RE + ']', 'g' );

// Attempts to allow node names from any language. ES5's `\w` regexp matches
// only latin characters, and the unicode \p{L} is not yet supported. So
// instead, we exclude reserved characters and match everything else.
const _wordChar = '[^' + _RESERVED_CHARS_RE + ']';
const _wordCharOrDot = '[^' + _RESERVED_CHARS_RE.replace( '\\.', '' ) + ']';

// Parent directories, delimited by '/' or ':'. Currently unused, but must
// be matched to parse the rest of the track name.
const _directoryRe = /*@__PURE__*/ /((?:WC+[\/:])*)/.source.replace( 'WC', _wordChar );

// Target node. May contain word characters (a-zA-Z0-9_) and '.' or '-'.
const _nodeRe = /*@__PURE__*/ /(WCOD+)?/.source.replace( 'WCOD', _wordCharOrDot );

// Object on target node, and accessor. May not contain reserved
// characters. Accessor may contain any character except closing bracket.
const _objectRe = /*@__PURE__*/ /(?:\.(WC+)(?:\[(.+)\])?)?/.source.replace( 'WC', _wordChar );

// Property and accessor. May not contain reserved characters. Accessor may
// contain any non-bracket characters.
const _propertyRe = /*@__PURE__*/ /\.(WC+)(?:\[(.+)\])?/.source.replace( 'WC', _wordChar );

const _trackRe = new RegExp( ''
  + '^'
  + _directoryRe
  + _nodeRe
  + _objectRe
  + _propertyRe
  + '$'
);

const _supportedObjectNames = [ 'material', 'materials', 'bones', 'map' ];

/** The result of `PropertyBinding.parseTrackName` (a group the track name lacks is `undefined` at runtime, like three). */
export interface ParseTrackNameResults {
  nodeName: string;
  objectName: string;
  objectIndex: string;
  propertyName: string;
  propertyIndex: string;
}

/** What a Composite reads of its AnimationObjectGroup. */
interface TargetGroup extends AnimationObjectGroupLike {
  subscribe_( path: string, parsedPath: ParseTrackNameResults ): PropertyBinding[];
}

class Composite {

  declare _targetGroup: TargetGroup;
  declare _bindings: PropertyBinding[];

  constructor( targetGroup: AnimationObjectGroupLike, path: string, optionalParsedPath?: object | null ) {

    const parsedPath = optionalParsedPath || PropertyBinding.parseTrackName( path );

    this._targetGroup = targetGroup as TargetGroup;
    this._bindings = ( targetGroup as TargetGroup ).subscribe_( path, parsedPath as ParseTrackNameResults );

  }

  getValue( array: BindingBuffer, offset: number ): void {

    this.bind(); // bind all binding

    const firstValidIndex = this._targetGroup.nCachedObjects_,
      binding = this._bindings[ firstValidIndex ];

    // and only call .getValue on the first
    if ( binding !== undefined ) binding.getValue( array, offset );

  }

  setValue( array: BindingBuffer, offset: number ): void {

    const bindings = this._bindings;

    for ( let i = this._targetGroup.nCachedObjects_, n = bindings.length; i !== n; ++ i ) {

      bindings[ i ]!.setValue( array, offset );

    }

  }

  bind(): void {

    const bindings = this._bindings;

    for ( let i = this._targetGroup.nCachedObjects_, n = bindings.length; i !== n; ++ i ) {

      bindings[ i ]!.bind();

    }

  }

  unbind(): void {

    const bindings = this._bindings;

    for ( let i = this._targetGroup.nCachedObjects_, n = bindings.length; i !== n; ++ i ) {

      bindings[ i ]!.unbind();

    }

  }

}

export { Composite };

type PropertyBindingMethod = ( this: PropertyBinding, buffer: BindingBuffer, offset: number ) => void;

// Note: This class uses a State pattern on a per-method basis:
// 'bind' sets 'this.getValue' / 'setValue' and shadows the
// prototype version of these methods with one that represents
// the bound state. When the property is not found, the methods
// become no-ops.

/** This holds a reference to a real property in the scene graph; used internally. */
class PropertyBinding {

  declare path: string;
  declare parsedPath: object;
  declare node: object | null;
  declare rootNode: Object3D | Skeleton;
  declare getValue: ( buffer: BindingBuffer, offset: number ) => void;
  declare setValue: ( buffer: BindingBuffer, offset: number ) => void;
  /** Set by `bind` (the object that owns the property, or a sub object when the path has an object name). */
  declare targetObject: AnimatedNodeLike;
  /** Set by `bind` for the array element, entire array and `fromArray`/`toArray` binding types. */
  declare resolvedProperty: any;
  declare propertyIndex: any;
  declare propertyName: string;
  declare static Composite: typeof Composite;
  declare BindingType: { Direct: 0; EntireArray: 1; ArrayElement: 2; HasFromToArray: 3 };
  declare Versioning: { None: 0; NeedsUpdate: 1; MatrixWorldNeedsUpdate: 2 };
  declare GetterByBindingType: PropertyBindingMethod[];
  declare SetterByBindingTypeAndVersioning: PropertyBindingMethod[][];

  /**
   * Constructs a new property binding.
   *
   * @param rootNode - The root node.
   * @param path - The path.
   * @param parsedPath - The parsed path.
   */
  constructor( rootNode: Object3D | Skeleton, path: string, parsedPath?: object | null ) {

    this.path = path;

    this.parsedPath = parsedPath || PropertyBinding.parseTrackName( path );

    this.node = PropertyBinding.findNode( rootNode, ( this.parsedPath as ParseTrackNameResults ).nodeName );

    this.rootNode = rootNode;

    // initial state of these methods that calls 'bind'
    this.getValue = this._getValue_unbound;
    this.setValue = this._setValue_unbound;

  }

  /** Factory method for creating a property binding (or, for an AnimationObjectGroup root, a Composite). */
  static create( root: object, path: string, parsedPath?: object | null ): PropertyBinding | Composite {

    if ( ! ( root && ( root as AnimationObjectGroupLike ).isAnimationObjectGroup ) ) {

      return new PropertyBinding( root as Object3D, path, parsedPath );

    } else {

      return new PropertyBinding.Composite( root as AnimationObjectGroupLike, path, parsedPath );

    }

  }

  /** Replaces spaces with underscores and removes unsupported characters from node names, to ensure compatibility with parseTrackName(). */
  static sanitizeNodeName( name: string ): string {

    return name.replace( /\s/g, '_' ).replace( _reservedRe, '' );

  }

  /**
   * Parses the given track name (an object path to an animated property) and
   * returns an object with information about the path. Matches strings in the following forms:
   *
   * - nodeName.property
   * - nodeName.property[accessor]
   * - nodeName.material.property[accessor]
   * - uuid.property[accessor]
   * - uuid.objectName[objectIndex].propertyName[propertyIndex]
   * - parentName/nodeName.property
   * - parentName/parentName/nodeName.property[index]
   * - .bone[Armature.DEF_cog].position
   * - scene:helium_balloon_model:helium_balloon_model.position
   */
  static parseTrackName( trackName: string ): ParseTrackNameResults {

    const matches = _trackRe.exec( trackName );

    if ( matches === null ) {

      throw new Error( 'THREE.PropertyBinding: Cannot parse trackName: ' + trackName );

    }

    const results = {
      // directoryName: matches[ 1 ], // (tschw) currently unused
      nodeName: matches[ 2 ],
      objectName: matches[ 3 ],
      objectIndex: matches[ 4 ],
      propertyName: matches[ 5 ], // required
      propertyIndex: matches[ 6 ]
    } as ParseTrackNameResults;

    const lastDot = ( results.nodeName && results.nodeName.lastIndexOf( '.' ) ) as number | undefined;

    if ( lastDot !== undefined && lastDot !== - 1 ) {

      const objectName = results.nodeName.substring( lastDot + 1 );

      // Object names must be checked against an allowlist. Otherwise, there
      // is no way to parse 'foo.bar.baz': 'baz' must be a property, but
      // 'bar' could be the objectName, or part of a nodeName (which can
      // include '.' characters).
      if ( _supportedObjectNames.indexOf( objectName ) !== - 1 ) {

        results.nodeName = results.nodeName.substring( 0, lastDot );
        results.objectName = objectName;

      }

    }

    if ( results.propertyName === null || results.propertyName.length === 0 ) {

      throw new Error( 'THREE.PropertyBinding: can not parse propertyName from trackName: ' + trackName );

    }

    return results;

  }

  /** Searches for a node in the hierarchy of the given root object by the given node name; `null` when there is none. */
  static findNode( root: object, nodeName: string | number ): object | null {

    const rootNode = root as AnimatedNodeLike;

    if ( nodeName === undefined || nodeName === '' || nodeName === '.' || nodeName === - 1 || nodeName === rootNode.name || nodeName === rootNode.uuid ) {

      return root;

    }

    // search into skeleton bones.
    if ( rootNode.skeleton ) {

      const bone = rootNode.skeleton.getBoneByName( nodeName as string );

      if ( bone !== undefined ) {

        return bone;

      }

    }

    // search into node subtree.
    if ( rootNode.children ) {

      const searchNodeSubtree = function ( children: AnimatedNodeLike[] ): AnimatedNodeLike | null {

        for ( let i = 0; i < children.length; i ++ ) {

          const childNode = children[ i ]!;

          if ( childNode.name === nodeName || childNode.uuid === nodeName ) {

            return childNode;

          }

          const result = searchNodeSubtree( childNode.children! );

          if ( result ) return result;

        }

        return null;

      };

      const subTreeNode = searchNodeSubtree( rootNode.children );

      if ( subTreeNode ) {

        return subTreeNode;

      }

    }

    return null;

  }

  // these are used to "bind" a nonexistent property
  _getValue_unavailable(): void {}
  _setValue_unavailable(): void {}

  // Getters

  _getValue_direct( buffer: BindingBuffer, offset: number ): void {

    buffer[ offset ] = this.targetObject[ this.propertyName ];

  }

  _getValue_array( buffer: BindingBuffer, offset: number ): void {

    const source = this.resolvedProperty;

    for ( let i = 0, n = source.length; i !== n; ++ i ) {

      buffer[ offset ++ ] = source[ i ];

    }

  }

  _getValue_arrayElement( buffer: BindingBuffer, offset: number ): void {

    buffer[ offset ] = this.resolvedProperty[ this.propertyIndex ];

  }

  _getValue_toArray( buffer: BindingBuffer, offset: number ): void {

    this.resolvedProperty.toArray( buffer, offset );

  }

  // Direct

  _setValue_direct( buffer: BindingBuffer, offset: number ): void {

    this.targetObject[ this.propertyName ] = buffer[ offset ];

  }

  _setValue_direct_setNeedsUpdate( buffer: BindingBuffer, offset: number ): void {

    this.targetObject[ this.propertyName ] = buffer[ offset ];
    this.targetObject.needsUpdate = true;

  }

  _setValue_direct_setMatrixWorldNeedsUpdate( buffer: BindingBuffer, offset: number ): void {

    this.targetObject[ this.propertyName ] = buffer[ offset ];
    this.targetObject.matrixWorldNeedsUpdate = true;

  }

  // EntireArray

  _setValue_array( buffer: BindingBuffer, offset: number ): void {

    const dest = this.resolvedProperty;

    for ( let i = 0, n = dest.length; i !== n; ++ i ) {

      dest[ i ] = buffer[ offset ++ ];

    }

  }

  _setValue_array_setNeedsUpdate( buffer: BindingBuffer, offset: number ): void {

    const dest = this.resolvedProperty;

    for ( let i = 0, n = dest.length; i !== n; ++ i ) {

      dest[ i ] = buffer[ offset ++ ];

    }

    this.targetObject.needsUpdate = true;

  }

  _setValue_array_setMatrixWorldNeedsUpdate( buffer: BindingBuffer, offset: number ): void {

    const dest = this.resolvedProperty;

    for ( let i = 0, n = dest.length; i !== n; ++ i ) {

      dest[ i ] = buffer[ offset ++ ];

    }

    this.targetObject.matrixWorldNeedsUpdate = true;

  }

  // ArrayElement

  _setValue_arrayElement( buffer: BindingBuffer, offset: number ): void {

    this.resolvedProperty[ this.propertyIndex ] = buffer[ offset ];

  }

  _setValue_arrayElement_setNeedsUpdate( buffer: BindingBuffer, offset: number ): void {

    this.resolvedProperty[ this.propertyIndex ] = buffer[ offset ];
    this.targetObject.needsUpdate = true;

  }

  _setValue_arrayElement_setMatrixWorldNeedsUpdate( buffer: BindingBuffer, offset: number ): void {

    this.resolvedProperty[ this.propertyIndex ] = buffer[ offset ];
    this.targetObject.matrixWorldNeedsUpdate = true;

  }

  // HasToFromArray

  _setValue_fromArray( buffer: BindingBuffer, offset: number ): void {

    this.resolvedProperty.fromArray( buffer, offset );

  }

  _setValue_fromArray_setNeedsUpdate( buffer: BindingBuffer, offset: number ): void {

    this.resolvedProperty.fromArray( buffer, offset );
    this.targetObject.needsUpdate = true;

  }

  _setValue_fromArray_setMatrixWorldNeedsUpdate( buffer: BindingBuffer, offset: number ): void {

    this.resolvedProperty.fromArray( buffer, offset );
    this.targetObject.matrixWorldNeedsUpdate = true;

  }

  _getValue_unbound( targetArray: BindingBuffer, offset: number ): void {

    this.bind();
    this.getValue( targetArray, offset );

  }

  _setValue_unbound( sourceArray: BindingBuffer, offset: number ): void {

    this.bind();
    this.setValue( sourceArray, offset );

  }

  /** Creates a getter / setter pair for the property tracked by this binding. */
  bind(): void {

    let targetObject: any = this.node;
    const parsedPath = this.parsedPath as ParseTrackNameResults;

    const objectName = parsedPath.objectName;
    const propertyName = parsedPath.propertyName;
    let propertyIndex: any = parsedPath.propertyIndex;

    if ( ! targetObject ) {

      targetObject = PropertyBinding.findNode( this.rootNode, parsedPath.nodeName );

      this.node = targetObject;

    }

    // set fail state so we can just 'return' on error
    this.getValue = this._getValue_unavailable;
    this.setValue = this._setValue_unavailable;

    // ensure there is a value node
    if ( ! targetObject ) {

      warn( 'PropertyBinding: No target node found for track: ' + this.path + '.' );
      return;

    }

    if ( objectName ) {

      let objectIndex: any = parsedPath.objectIndex;

      // special cases were we need to reach deeper into the hierarchy to get the face materials....
      switch ( objectName ) {

        case 'materials':

          if ( ! targetObject.material ) {

            error( 'PropertyBinding: Can not bind to material as node does not have a material.', this );
            return;

          }

          if ( ! targetObject.material.materials ) {

            error( 'PropertyBinding: Can not bind to material.materials as node.material does not have a materials array.', this );
            return;

          }

          targetObject = targetObject.material.materials;

          break;

        case 'bones':

          if ( ! targetObject.skeleton ) {

            error( 'PropertyBinding: Can not bind to bones as node does not have a skeleton.', this );
            return;

          }

          // potential future optimization: skip this if propertyIndex is already an integer
          // and convert the integer string to a true integer.

          targetObject = targetObject.skeleton.bones;

          // support resolving morphTarget names into indices.
          for ( let i = 0; i < targetObject.length; i ++ ) {

            if ( targetObject[ i ].name === objectIndex ) {

              objectIndex = i;
              break;

            }

          }

          break;

        case 'map':

          if ( 'map' in targetObject ) {

            targetObject = targetObject.map;
            break;

          }

          if ( ! targetObject.material ) {

            error( 'PropertyBinding: Can not bind to material as node does not have a material.', this );
            return;

          }

          if ( ! targetObject.material.map ) {

            error( 'PropertyBinding: Can not bind to material.map as node.material does not have a map.', this );
            return;

          }

          targetObject = targetObject.material.map;
          break;

        default:

          if ( targetObject[ objectName ] === undefined ) {

            error( 'PropertyBinding: Can not bind to objectName of node undefined.', this );
            return;

          }

          targetObject = targetObject[ objectName ];

      }


      if ( objectIndex !== undefined ) {

        if ( targetObject[ objectIndex ] === undefined ) {

          error( 'PropertyBinding: Trying to bind to objectIndex of objectName, but is undefined.', this, targetObject );
          return;

        }

        targetObject = targetObject[ objectIndex ];

      }

    }

    // resolve property
    const nodeProperty = targetObject[ propertyName ];

    if ( nodeProperty === undefined ) {

      const nodeName = parsedPath.nodeName;

      error( 'PropertyBinding: Trying to update property for track: ' + nodeName +
        '.' + propertyName + ' but it wasn\'t found.', targetObject );
      return;

    }

    // determine versioning scheme
    let versioning: 0 | 1 | 2 = this.Versioning.None;

    this.targetObject = targetObject;

    if ( targetObject.isMaterial === true ) {

      versioning = this.Versioning.NeedsUpdate;

    } else if ( targetObject.isObject3D === true ) {

      versioning = this.Versioning.MatrixWorldNeedsUpdate;

    }

    // determine how the property gets bound
    let bindingType: 0 | 1 | 2 | 3 = this.BindingType.Direct;

    if ( propertyIndex !== undefined ) {

      // access a sub element of the property array (only primitives are supported right now)

      if ( propertyName === 'morphTargetInfluences' ) {

        // potential optimization, skip this if propertyIndex is already an integer, and convert the integer string to a true integer.

        // support resolving morphTarget names into indices.
        if ( ! targetObject.geometry ) {

          error( 'PropertyBinding: Can not bind to morphTargetInfluences because node does not have a geometry.', this );
          return;

        }

        if ( ! targetObject.geometry.morphAttributes ) {

          error( 'PropertyBinding: Can not bind to morphTargetInfluences because node does not have a geometry.morphAttributes.', this );
          return;

        }

        if ( targetObject.morphTargetDictionary[ propertyIndex ] !== undefined ) {

          propertyIndex = targetObject.morphTargetDictionary[ propertyIndex ];

        }

      }

      bindingType = this.BindingType.ArrayElement;

      this.resolvedProperty = nodeProperty;
      this.propertyIndex = propertyIndex;

    } else if ( nodeProperty.fromArray !== undefined && nodeProperty.toArray !== undefined ) {

      // must use copy for Object3D.Euler/Quaternion

      bindingType = this.BindingType.HasFromToArray;

      this.resolvedProperty = nodeProperty;

    } else if ( Array.isArray( nodeProperty ) ) {

      bindingType = this.BindingType.EntireArray;

      this.resolvedProperty = nodeProperty;

    } else {

      this.propertyName = propertyName;

    }

    // select getter / setter
    this.getValue = this.GetterByBindingType[ bindingType ]!;
    this.setValue = this.SetterByBindingTypeAndVersioning[ bindingType ]![ versioning ]!;

  }

  /** Unbinds the property. */
  unbind(): void {

    this.node = null;

    // back to the prototype version of getValue / setValue
    // note: avoiding to mutate the shape of 'this' via 'delete'
    this.getValue = this._getValue_unbound;
    this.setValue = this._setValue_unbound;

  }

}

PropertyBinding.Composite = Composite;

PropertyBinding.prototype.BindingType = {
  Direct: 0,
  EntireArray: 1,
  ArrayElement: 2,
  HasFromToArray: 3
};

PropertyBinding.prototype.Versioning = {
  None: 0,
  NeedsUpdate: 1,
  MatrixWorldNeedsUpdate: 2
};

PropertyBinding.prototype.GetterByBindingType = [

  PropertyBinding.prototype._getValue_direct,
  PropertyBinding.prototype._getValue_array,
  PropertyBinding.prototype._getValue_arrayElement,
  PropertyBinding.prototype._getValue_toArray,

];

PropertyBinding.prototype.SetterByBindingTypeAndVersioning = [

  [
    // Direct
    PropertyBinding.prototype._setValue_direct,
    PropertyBinding.prototype._setValue_direct_setNeedsUpdate,
    PropertyBinding.prototype._setValue_direct_setMatrixWorldNeedsUpdate,

  ], [

    // EntireArray

    PropertyBinding.prototype._setValue_array,
    PropertyBinding.prototype._setValue_array_setNeedsUpdate,
    PropertyBinding.prototype._setValue_array_setMatrixWorldNeedsUpdate,

  ], [

    // ArrayElement
    PropertyBinding.prototype._setValue_arrayElement,
    PropertyBinding.prototype._setValue_arrayElement_setNeedsUpdate,
    PropertyBinding.prototype._setValue_arrayElement_setMatrixWorldNeedsUpdate,

  ], [

    // HasToFromArray
    PropertyBinding.prototype._setValue_fromArray,
    PropertyBinding.prototype._setValue_fromArray_setNeedsUpdate,
    PropertyBinding.prototype._setValue_fromArray_setMatrixWorldNeedsUpdate,

  ]

];

export { PropertyBinding };
