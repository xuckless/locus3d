// ShaderMaterial whose GLSL is used as written, without the built-in uniform and attribute declarations; behaviour-identical to three.js RawShaderMaterial.
// Translated from three.js r187 src/materials/RawShaderMaterial.js

import { ShaderMaterial } from './ShaderMaterial.ts';
import type { ShaderMaterialParameters } from './ShaderMaterial.ts';

export class RawShaderMaterial extends ShaderMaterial {

  declare readonly isRawShaderMaterial: boolean;

  constructor( parameters?: ShaderMaterialParameters ) {

    super( parameters );

    this.isRawShaderMaterial = true;

    this.type = 'RawShaderMaterial';

  }

}
