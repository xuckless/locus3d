// Minimal structural shapes of DOM objects that Timer accepts (no runtime imports).

/** What Timer reads from a Document: the visibility flag and event registration. */
export interface TimerDocumentLike {
  hidden: boolean;
  addEventListener( type: 'visibilitychange', listener: () => void, options?: boolean ): void;
  removeEventListener( type: 'visibilitychange', listener: () => void ): void;
}
