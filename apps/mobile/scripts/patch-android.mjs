// Run after `tauri android init`: what the generated Android project needs for FlowKVM Remote.
//
// Android 16 and later only let apps reach devices on the local network (your PCs) with the
// "Local network access" permission. Declared in the manifest and asked for when the app opens.
//
//   node scripts/patch-android.mjs
import { readFileSync, writeFileSync, readdirSync, statSync, copyFileSync, mkdirSync } from "node:fs";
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
// "Let the PC control this phone": the accessibility service (android/ControlService.kt) that
// plays the PC's mouse and keyboard here. The user turns it on in Settings → Accessibility.
const src = new URL("../android/", import.meta.url);
const pkgDir = join(activity, "..");
copyFileSync(new URL("ControlService.kt", src), join(pkgDir, "ControlService.kt"));
const xmlDir = new URL("res/xml/", root);
mkdirSync(xmlDir, { recursive: true });
copyFileSync(new URL("flowkvm_control.xml", src), new URL("flowkvm_control.xml", xmlDir));
const strings = new URL("res/values/strings.xml", root);
let st = readFileSync(strings, "utf8");
if (!st.includes("flowkvm_control_description")) {
  st = st.replace(
    "</resources>",
    `    <string name="flowkvm_control_description">"Lets your PC's mouse and keyboard control this phone while FlowKVM Remote is connected: a pointer, taps, swipes, scrolling and typing."</string>\n</resources>`,
  );
  writeFileSync(strings, st);
}
m = readFileSync(manifest, "utf8");
if (!m.includes(".ControlService")) {
  m = m.replace(
    "</application>",
    `    <service
            android:name=".ControlService"
            android:exported="false"
            android:label="FlowKVM Remote"
            android:permission="android.permission.BIND_ACCESSIBILITY_SERVICE">
            <intent-filter>
                <action android:name="android.accessibilityservice.AccessibilityService" />
            </intent-filter>
            <meta-data
                android:name="android.accessibilityservice"
                android:resource="@xml/flowkvm_control" />
        </service>
    </application>`,
  );
  writeFileSync(manifest, m);
}
console.log("Android project patched: local network access, microphone, camera and PC control");
