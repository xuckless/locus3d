// Color-space registry and conversions (sRGB / linear sRGB), plus the single sRGB transfer-function implementation.
// Translated from three.js r187 src/math/ColorManagement.js

import { SRGBColorSpace, LinearSRGBColorSpace, SRGBTransfer, LinearTransfer, NoColorSpace } from '../constants.ts';
import type { ColorSpaceTransfer } from '../constants.ts';
import { Matrix3 } from './Matrix3.ts';
import type { Color } from './Color.ts';
import type { Vector3 } from './Vector3.ts';

const LINEAR_REC709_TO_XYZ = /*@__PURE__*/ new Matrix3().set(
  0.4123908, 0.3575843, 0.1804808,
  0.2126390, 0.7151687, 0.0721923,
  0.0193308, 0.1191948, 0.9505322
);

const XYZ_TO_LINEAR_REC709 = /*@__PURE__*/ new Matrix3().set(
  3.2409699, - 1.5373832, - 0.4986108,
  - 0.9692436, 1.8759675, 0.0415551,
  0.0556301, - 0.2039770, 1.0569715
);

export interface ColorSpaceDefinition {
  primaries: [number, number, number, number, number, number];
  whitePoint: [number, number];
  transfer: ColorSpaceTransfer;
  toXYZ: Matrix3;
  fromXYZ: Matrix3;
  luminanceCoefficients: [number, number, number];
  workingColorSpaceConfig?: { unpackColorSpace: string };
  outputColorSpaceConfig?: { drawingBufferColorSpace: string; toneMappingMode?: 'extended' | 'standard' };
}

export interface ColorManagement {
  enabled: boolean;
  workingColorSpace: string;
  spaces: Record<string, ColorSpaceDefinition>;
  convert: ( color: Color, sourceColorSpace: string, targetColorSpace: string ) => Color;
  workingToColorSpace: ( color: Color, targetColorSpace: string ) => Color;
  colorSpaceToWorking: ( color: Color, sourceColorSpace: string ) => Color;
  getPrimaries: ( colorSpace: string ) => [number, number, number, number, number, number];
  getTransfer: ( colorSpace: string ) => ColorSpaceTransfer;
  getToneMappingMode: ( colorSpace: string ) => 'extended' | 'standard';
  getLuminanceCoefficients: ( target: Vector3, colorSpace?: string ) => Vector3;
  define: ( colorSpaces: Record<string, ColorSpaceDefinition> ) => void;
  _getMatrix: ( targetMatrix: Matrix3, sourceColorSpace: string, targetColorSpace: string ) => Matrix3;
  _getDrawingBufferColorSpace: ( colorSpace: string ) => string | undefined;
  _getUnpackColorSpace: ( colorSpace?: string ) => string | undefined;
}

function createColorManagement(): ColorManagement {

  const ColorManagement: ColorManagement = {

    enabled: true,

    workingColorSpace: LinearSRGBColorSpace,

    spaces: {},

    convert: function ( color, sourceColorSpace, targetColorSpace ) {

      if ( this.enabled === false || sourceColorSpace === targetColorSpace || ! sourceColorSpace || ! targetColorSpace ) {

        return color;

      }

      if ( this.spaces[ sourceColorSpace ]!.transfer === SRGBTransfer ) {

        color.r = SRGBToLinear( color.r );
        color.g = SRGBToLinear( color.g );
        color.b = SRGBToLinear( color.b );

      }

      if ( this.spaces[ sourceColorSpace ]!.primaries !== this.spaces[ targetColorSpace ]!.primaries ) {

        color.applyMatrix3( this.spaces[ sourceColorSpace ]!.toXYZ );
        color.applyMatrix3( this.spaces[ targetColorSpace ]!.fromXYZ );

      }

      if ( this.spaces[ targetColorSpace ]!.transfer === SRGBTransfer ) {

        color.r = LinearToSRGB( color.r );
        color.g = LinearToSRGB( color.g );
        color.b = LinearToSRGB( color.b );

      }

      return color;

    },

    workingToColorSpace: function ( color, targetColorSpace ) {

      return this.convert( color, this.workingColorSpace, targetColorSpace );

    },

    colorSpaceToWorking: function ( color, sourceColorSpace ) {

      return this.convert( color, sourceColorSpace, this.workingColorSpace );

    },

    getPrimaries: function ( colorSpace ) {

      return this.spaces[ colorSpace ]!.primaries;

    },

    getTransfer: function ( colorSpace ) {

      if ( colorSpace === NoColorSpace ) return LinearTransfer;

      return this.spaces[ colorSpace ]!.transfer;

    },

    getToneMappingMode: function ( colorSpace ) {

      return this.spaces[ colorSpace ]!.outputColorSpaceConfig!.toneMappingMode || 'standard';

    },

    getLuminanceCoefficients: function ( this: ColorManagement, target, colorSpace = this.workingColorSpace ) {

      return target.fromArray( this.spaces[ colorSpace ]!.luminanceCoefficients );

    },

    define: function ( colorSpaces ) {

      Object.assign( this.spaces, colorSpaces );

    },

    // Internal APIs

    _getMatrix: function ( targetMatrix, sourceColorSpace, targetColorSpace ) {

      return targetMatrix
        .copy( this.spaces[ targetColorSpace ]!.fromXYZ )
        .multiply( this.spaces[ sourceColorSpace ]!.toXYZ );

    },

    _getDrawingBufferColorSpace: function ( colorSpace ) {

      return this.spaces[ colorSpace ]!.outputColorSpaceConfig!.drawingBufferColorSpace;

    },

    _getUnpackColorSpace: function ( this: ColorManagement, colorSpace = this.workingColorSpace ) {

      return this.spaces[ colorSpace ]!.workingColorSpaceConfig!.unpackColorSpace;

    },

  };

  /******************************************************************************
   * sRGB definitions
   */

  const REC709_PRIMARIES: ColorSpaceDefinition['primaries'] = [ 0.640, 0.330, 0.300, 0.600, 0.150, 0.060 ];
  const REC709_LUMINANCE_COEFFICIENTS: ColorSpaceDefinition['luminanceCoefficients'] = [ 0.2126, 0.7152, 0.0722 ];
  const D65: ColorSpaceDefinition['whitePoint'] = [ 0.3127, 0.3290 ];

  ColorManagement.define( {

    [ LinearSRGBColorSpace ]: {
      primaries: REC709_PRIMARIES,
      whitePoint: D65,
      transfer: LinearTransfer,
      toXYZ: LINEAR_REC709_TO_XYZ,
      fromXYZ: XYZ_TO_LINEAR_REC709,
      luminanceCoefficients: REC709_LUMINANCE_COEFFICIENTS,
      workingColorSpaceConfig: { unpackColorSpace: SRGBColorSpace },
      outputColorSpaceConfig: { drawingBufferColorSpace: SRGBColorSpace }
    },

    [ SRGBColorSpace ]: {
      primaries: REC709_PRIMARIES,
      whitePoint: D65,
      transfer: SRGBTransfer,
      toXYZ: LINEAR_REC709_TO_XYZ,
      fromXYZ: XYZ_TO_LINEAR_REC709,
      luminanceCoefficients: REC709_LUMINANCE_COEFFICIENTS,
      outputColorSpaceConfig: { drawingBufferColorSpace: SRGBColorSpace }
    },

  } );

  return ColorManagement;

}

export const ColorManagement = /*@__PURE__*/ createColorManagement();

export function SRGBToLinear( c: number ): number {

  return ( c < 0.04045 ) ? c * 0.0773993808 : Math.pow( c * 0.9478672986 + 0.0521327014, 2.4 );

}

export function LinearToSRGB( c: number ): number {

  return ( c < 0.0031308 ) ? c * 12.92 : 1.055 * ( Math.pow( c, 0.41666 ) ) - 0.055;

}
