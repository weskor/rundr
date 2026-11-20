// What every `ipcMain.handle` answer looks like on the wire, between main and the preload.
//
// Handlers never throw across `ipcRenderer.invoke`: Electron would turn the error into a string
// with its own prefix and drop every property. They answer with a `Reply` instead, and the
// preload turns a failed one back into a rejection (an `Error` with the plain message, or the
// `GenerateRejection` object for `generate`). Types only: nothing here is bundled.

export type Reply<T> =
  | { ok: true; value: T }
  | { ok: false; message: string; code?: 1 | 2 | 3 }; // `code` is set by `generate` only
