import { cpSync, mkdirSync, rmSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const root = dirname(fileURLToPath(import.meta.url));
const out = join(root, "dist");

rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
for (const name of ["index.html", "styles.css", "app.js", "i18n.js", "workspace.html", "workspace.css", "original-routes.js", "workspace.js", "finance.js", "tables.js", "ai.js", "special.js", "report_designer.js", "sch.js", "business.js", "system.js", "wm.js", "wm2.js", "wm3.js", "wm4.js", "wm5.js", "wm6.js", "wm7.js", "wm8.js", "wm9.js"]) {
  cpSync(join(root, name), join(out, name));
}
console.log("Built static files into " + out);
