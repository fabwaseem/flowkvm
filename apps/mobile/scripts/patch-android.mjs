// Run after `tauri android init`: what the generated Android project needs for FlowKVM Remote.
//
// Android 16 and later only let apps reach devices on the local network (your PCs) with the
// "Local network access" permission. Declared in the manifest and asked for when the app opens.
//
//   node scripts/patch-android.mjs
import { readFileSync, writeFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";

const root = new URL("../src-tauri/gen/android/app/src/main/", import.meta.url);

const manifest = new URL("AndroidManifest.xml", root);
let m = readFileSync(manifest, "utf8");
if (!m.includes("ACCESS_LOCAL_NETWORK")) {
  m = m.replace(
    /(<manifest[^>]*>)/,
    `$1\n    <uses-permission android:name="android.permission.ACCESS_LOCAL_NETWORK" />`,
  );
  writeFileSync(manifest, m);
}
// "Use as the PC's microphone / camera": the web page asks for them (Android asks the user).
for (const perm of ["RECORD_AUDIO", "MODIFY_AUDIO_SETTINGS", "CAMERA"]) {
  if (!m.includes(`android.permission.${perm}"`)) {
    m = m.replace(/(<manifest[^>]*>)/, `$1\n    <uses-permission android:name="android.permission.${perm}" />`);
  }
}
writeFileSync(manifest, m);

// MainActivity.kt lives under java/<package path>/.
const find = (dir) => {
  for (const e of readdirSync(dir)) {
    const p = join(dir, e);
    if (statSync(p).isDirectory()) {
      const f = find(p);
      if (f) return f;
    } else if (e === "MainActivity.kt") return p;
  }
  return null;
};
const activity = find(new URL("java", root).pathname.replace(/^\/([A-Za-z]:)/, "$1"));
if (!activity) throw new Error("MainActivity.kt not found");
let a = readFileSync(activity, "utf8");
if (!a.includes("ACCESS_LOCAL_NETWORK")) {
  a = a.replace(
    /    super\.onCreate\(savedInstanceState\)\r?\n/,
    `    super.onCreate(savedInstanceState)
    // Reaching PCs on the local network needs this permission on Android 16 and later.
    if (android.os.Build.VERSION.SDK_INT >= 36 &&
      checkSelfPermission("android.permission.ACCESS_LOCAL_NETWORK") != android.content.pm.PackageManager.PERMISSION_GRANTED) {
      requestPermissions(arrayOf("android.permission.ACCESS_LOCAL_NETWORK"), 1)
    }
`,
  );
  if (!a.includes("ACCESS_LOCAL_NETWORK")) throw new Error("couldn't patch MainActivity.kt");
  writeFileSync(activity, a);
}
console.log("Android project patched: local network access, microphone and camera");
