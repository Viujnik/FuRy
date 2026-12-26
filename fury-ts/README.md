# Use FuRy from JavaScript or TypeScript

A browser build needs the WASM module and the registry generated for your models. Load them together. A `WasmRegistry` belongs to one client, so you can hold separate registries for accounts and shipping or for two versions of an API.

The [tested release builds](../docs/readiness/evidence/2A.md) use wasm-pack 0.15.0 and Node 22.14.0. The wasm32 graph resolves pin-project-lite 0.2.19 through futures-util and js-sys. The Node and web builds passed the binding checks with the same generated declarations.

The constructor checks the 4 MiB limit before copying the JavaScript bytes. It imports the fixed-width registry cache and resolves field names by their declared positions, including when a frame supplies fields in another order. It throws on invalid cache data, including duplicate fields. [Registry limits](../fury-core/README.md#restoring-a-model) · [Tested versions](../docs/readiness/evidence/1A.md)

```typescript
import init, { WasmRegistry } from "@fury/wasm-core";

await init();
const accounts = new WasmRegistry(registryBytes);
const users = accounts.decodePage("User", responseBytes, 50);
console.log(users[0]?.id); // 9007199254740993n for that PostgreSQL bigint
```

The scoped reader returns Int64 and UInt64 as `bigint`. It omits a missing field and returns `null` for an explicit null. Supply the maximum number of rows your endpoint promises.

## Open a single record

```typescript
const user = accounts.openRecord("User", frameBytes);
try {
    user.setString("display_name", "Ana Gómez");
    const editedFrame = user.toFinishedBytes();
    console.log(editedFrame.length);
} finally {
    user.free();
}
```

Use `getBigInt` and `setBigInt` when working with exact Int64 or UInt64 fields on a record. JavaScript dates have millisecond precision. The WASM input buffer and objects returned to JavaScript live in different memory. Limit the body size before buffering it. Release a registry with `free()` when its client is finished with it.

Generated UUID properties are strings. An invalid UUID fails before changing the record. The TypeScript generator reports the model and field when it encounters a list, map or nested object.

Existing applications can load their global registry with `loadRegistry` and use generated classes or global `decodePage`. Each successful load adds or replaces models and retains unrelated entries. Use a fresh `WasmRegistry` for each independent bundle. The global decoder returns small 64-bit integers as numbers and larger ones as bigint. [Code generation](../fury-cli/README.md) · [A complete browser example](../examples/python/postgresql/browser-records/INTERNALS.md)
