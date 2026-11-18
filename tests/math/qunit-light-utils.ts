// three's runStdLightTests (test/unit/utils/qunit-utils.js) for the QUnit shim: copy/clone and JSON writing checks.
import { QUnit, equalKey } from './qunit-shim.ts';
import { ObjectLoader } from '../../js/src/loaders/ObjectLoader.ts';

/* eslint-disable @typescript-eslint/no-explicit-any -- drives any light class through the same untyped surface */

// Compare json file with its source Light.
const checkLightJsonWriting = ( assert: any, light: any, json: any ) => {

  assert.equal( json.metadata.version, '4.7', 'check metadata version' );

  const object = json.object;
  equalKey( assert, light, object, 'type' );
  equalKey( assert, light, object, 'uuid' );
  assert.equal( object.id, undefined, 'should not persist id' );

};

// Check parsing and reconstruction of json Light
const checkLightJsonReading = ( assert: any, json: any, light: any ) => {

  const loader = new ObjectLoader();
  const outputLight = loader.parse( json );

  assert.smartEqual( outputLight, light, 'Reconstruct Light from ObjectLoader' );

};

// Verify light -> json -> light
const checkLightJsonRoundtrip = ( assert: any, light: any ) => {

  const json = light.toJSON();
  checkLightJsonWriting( assert, light, json );
  checkLightJsonReading( assert, json, light );

};

const checkLightCopyClone = ( assert: any, light: any ) => {

  // copy
  const newLight = new light.constructor( 0xc0ffee );
  newLight.copy( light );

  assert.notEqual( newLight.uuid, light.uuid, 'Copied light\'s UUID differs from original' );
  assert.notEqual( newLight.id, light.id, 'Copied light\'s id differs from original' );
  assert.smartEqual( newLight, light, 'Copied light is equal to original' );

  // real copy?
  newLight.color.setHex( 0xc0ffee );
  assert.notStrictEqual( newLight.color.getHex(), light.color.getHex(), 'Copied light is independent from original' );

  // Clone
  const clone = light.clone(); // better get a new clone
  assert.notEqual( clone.uuid, light.uuid, 'Cloned light\'s UUID differs from original' );
  assert.notEqual( clone.id, light.id, 'Clone light\'s id differs from original' );
  assert.smartEqual( clone, light, 'Clone light is equal to original' );

  // real clone?
  clone.color.setHex( 0xc0ffee );
  assert.notStrictEqual( clone.color.getHex(), light.color.getHex(), 'Clone light is independent from original' );

  if ( light.type !== 'Light' ) {

    // json round trip with clone
    checkLightJsonRoundtrip( assert, clone );

  }

};

/** Runs the common light tests on every light of `lights`. */
export const runStdLightTests = ( assert: any, lights: any[] ) => {

  for ( let i = 0, l = lights.length; i < l; i ++ ) {

    const light = lights[ i ];

    // copy and clone
    checkLightCopyClone( assert, light );

    // THREE.Light doesn't get parsed by ObjectLoader as it's only used as an abstract base class - so we skip the JSON tests
    if ( light.type !== 'Light' ) {

      checkLightJsonRoundtrip( assert, light );

    }

  }

};

export { QUnit };
