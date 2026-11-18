// Structural shape of what Light.registerNode accepts from the node system (out of scope; no runtime imports).

/** An analytic light node class registered with Light.registerNode (constructed by the node renderer); only stored. */
export interface LightNodeClassLike<TLight> {
  new ( light: TLight ): unknown;
}
