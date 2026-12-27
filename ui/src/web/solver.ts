/** Arama işçisi: masaüstündeki çözüm sürecinin karşılığı. Durdurmak için kapatılır. */
import * as core from "./pkg/snp.js";

const post = (m: string | null) => (self as unknown as Worker).postMessage(m);
self.onmessage = ({ data }: MessageEvent<{ module: WebAssembly.Module; request: string }>) => {
  core.initSync({ module: data.module });
  core.solve(data.request, post);
  post(null);
};
