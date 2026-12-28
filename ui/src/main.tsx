import { createRoot } from "react-dom/client";
import { App } from "./App";
import { failure } from "./api";
import * as store from "./store";
import "./style.css";
import "./atolye.css";
import "./belge.css";
import "./giris.css";
import "./sektor.css";
import "./cam.css";
import "./hakkinda.css";
import "./baglanti.css";
import "./pano.css";
import "./erp.css";
import "./duzen.css";

createRoot(document.getElementById("root")!).render(<App />);
store.start().catch((e) => store.set({ notice: failure(e) }));
if (import.meta.env.DEV) Object.assign(window, { snp: store });
