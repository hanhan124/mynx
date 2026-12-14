// Verify that every R runtime file is present in both delivery paths:
// Tauri's main-app resources (macOS and Windows) and the Windows installer's
// compile-time resource manifest.
const fs = require("fs");
const path = require("path");

const root = path.join(__dirname, "..");
const appRoot = path.join(root, "src-tauri");
const rRoot = path.join(appRoot, "r");
const installerRRoot = path.join(root, "installer", "src-tauri", "resources", "r");
const tauriConfig = JSON.parse(
  fs.readFileSync(path.join(appRoot, "tauri.conf.json"), "utf8"),
);
const generated = fs.readFileSync(
  path.join(root, "installer", "src-tauri", "src", "generated_resources.rs"),
  "utf8",
);

function walk(directory) {
  return fs.readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const full = path.join(directory, entry.name);
    return entry.isDirectory() ? walk(full) : [full];
  });
}

if (tauriConfig.bundle?.resources?.["r/"] !== "r/") {
  throw new Error("主应用 Tauri 配置缺少 r/ 资源映射");
}

const files = walk(rRoot).map((full) =>
  path.relative(rRoot, full).split(path.sep).join("/"),
);
const errors = [];
for (const relative of files) {
  if (!generated.includes(`("r/${relative}",`)) {
    errors.push(`Windows 安装器清单缺少 R 资源: r/${relative}`);
  }

  const mainFile = path.join(rRoot, relative);
  const installerFile = path.join(installerRRoot, relative);
  const paths = `src-tauri/r/${relative} → installer/src-tauri/resources/r/${relative}`;
  if (!fs.statSync(installerFile, { throwIfNoEntry: false })?.isFile()) {
    errors.push(`Windows 安装器缺少 R 资源文件: ${paths}`);
  } else if (!fs.readFileSync(mainFile).equals(fs.readFileSync(installerFile))) {
    errors.push(`Windows 安装器 R 资源字节内容不一致: ${paths}`);
  }
}
if (errors.length) {
  throw new Error(errors.join("\n"));
}

console.log(`✅ R 资源完整：主应用 + Windows 安装器共 ${files.length} 个文件`);
