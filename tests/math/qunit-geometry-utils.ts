// three's runStdGeometryTests (test/unit/utils/qunit-utils.js) for the QUnit shim: clone and JSON writing checks.
import { QUnit, equalKey } from './qunit-shim.ts';
import { ObjectLoader } from '../../js/src/loaders/ObjectLoader.ts';

/* eslint-disable @typescript-eslint/no-explicit-any -- drives any geometry class through the same untyped surface */

const getDifferingProp = ( geometryA: any, geometryB: any ) => {

  const geometryKeys = Object.keys( geometryA );
  const cloneKeys = Object.keys( geometryB );

  let differingProp: string | undefined = undefined;

  for ( let i = 0, l = geometryKeys.length; i < l; i ++ ) {

    const key = geometryKeys[ i ]!;

    if ( cloneKeys.indexOf( key ) < 0 ) {

      differingProp = key;
      break;

    }

  }

  return differingProp;

};

// Compare json file with its source geometry.
const checkGeometryJsonWriting = ( assert: any, geom: any, json: any ) => {

  assert.equal( json.metadata.version, '4.7', 'check metadata version' );
  equalKey( assert, geom, json, 'type' );
  equalKey( assert, geom, json, 'uuid' );
  assert.equal( json.id, undefined, 'should not persist id' );

  const params = geom.parameters;
  if ( ! params ) {

    return;

  }

  // All parameters from geometry should be persisted.
  let keys = Object.keys( params );
  for ( let i = 0, l = keys.length; i < l; i ++ ) {

    equalKey( assert, params, json, keys[ i ]! );

  }

  // All parameters from json should be transferred to the geometry.
  // json is flat. Ignore first level json properties that are not parameters.
  const notParameters = [ 'metadata', 'uuid', 'type', 'name' ];
  keys = Object.keys( json );
  for ( let i = 0, l = keys.length; i < l; i ++ ) {

    const key = keys[ i ]!;
    if ( notParameters.indexOf( key ) === - 1 ) equalKey( assert, params, json, key );

  }

};

// Check parsing and reconstruction of json geometry
const checkGeometryJsonReading = ( assert: any, json: any, geom: any ) => {

  const wrap = [ json ];

  const loader = new ObjectLoader();
  const output = loader.parseGeometries( wrap );

  assert.ok( output[ geom.uuid ], 'geometry matching source uuid not in output' );
  // assert.smartEqual( output[ geom.uuid ], geom, 'Reconstruct geometry from ObjectLoader' );

  const differing = getDifferingProp( output[ geom.uuid ], geom );
  if ( differing ) console.log( differing );

  let differingProp = getDifferingProp( output[ geom.uuid ], geom );
  assert.ok( differingProp === undefined, 'properties are equal' );

  differingProp = getDifferingProp( geom, output[ geom.uuid ] );
  assert.ok( differingProp === undefined, 'properties are equal' );

};

// Verify geom -> json -> geom
const checkGeometryJsonRoundtrip = ( assert: any, geom: any ) => {

  const json = geom.toJSON();
  checkGeometryJsonWriting( assert, geom, json );
  checkGeometryJsonReading( assert, json, geom );

};

const checkGeometryClone = ( assert: any, geom: any ) => {

  // Clone
  const copy = geom.clone();
  assert.notEqual( copy.uuid, geom.uuid, 'clone uuid should differ from original' );
  assert.notEqual( copy.id, geom.id, 'clone id should differ from original' );

  let differingProp = getDifferingProp( geom, copy );
  assert.ok( differingProp === undefined, 'properties are equal' );

  differingProp = getDifferingProp( copy, geom );
  assert.ok( differingProp === undefined, 'properties are equal' );

  // json round trip with clone
  checkGeometryJsonRoundtrip( assert, copy );

};

/** Runs the common geometry tests (clone, JSON round trip) on every geometry of `geometries`. */
export const runStdGeometryTests = ( assert: any, geometries: any[] ) => {

  for ( let i = 0, l = geometries.length; i < l; i ++ ) {

    const geom = geometries[ i ];

    // Clone
    checkGeometryClone( assert, geom );

    // json round trip
    checkGeometryJsonRoundtrip( assert, geom );

  }

};

export { QUnit };
