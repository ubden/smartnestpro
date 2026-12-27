/** Tarayıcının kendi deposu (IndexedDB): iki kayıt, ayarlar ve kurtarma dosyası. */
const base = new Promise<IDBDatabase>((done, fail) => {
  const r = indexedDB.open("smartnestpro", 1);
  r.onupgradeneeded = () => void r.result.createObjectStore("dosya");
  r.onsuccess = () => done(r.result);
  r.onerror = () => fail(r.error);
});
async function run<T>(mode: IDBTransactionMode, f: (s: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  const s = (await base).transaction("dosya", mode).objectStore("dosya");
  return new Promise((done, fail) => {
    const r = f(s);
    r.onsuccess = () => done(r.result);
    r.onerror = () => fail(r.error);
  });
}
export const read = (key: string) => run<Uint8Array | undefined>("readonly", (s) => s.get(key));
export const write = (key: string, bytes: Uint8Array) => run("readwrite", (s) => s.put(bytes, key));
export const drop = (key: string) => run("readwrite", (s) => s.delete(key));
