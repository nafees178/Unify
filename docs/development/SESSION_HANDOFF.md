# Session Handoff

To continue cleanly in a fresh session:
1. Read `docs/development/CURRENT_STATE.md`, `IMPLEMENTATION_STATUS.md`, and `TECHNICAL_DEBT.md`.
2. Environment:
   - Windows 11 x64, Rust 1.101.0, MSVC 2022 BuildTools, Node 22 / pnpm 10.
   - `JAVA_HOME=C:\Users\Nafees\.jdks\jbr-17.0.14`
   - `ANDROID_HOME=D:\AndroidStudio` (NDK `30.0.16248370`, CMake `4.4.5`, Platform `android-37.0`)
   - `apps/android/local.properties` points to `D:\AndroidStudio` (gitignored).
   - `AI/` is gitignored and holds `Unify-Master-Implementation-Plan.md` for reference.
3. Git rules:
   - Commit and push frequently to `origin main` strictly under user's git identity (`Nafees Ansari <70885999+nafees178@users.noreply.github.com>`). Never add AI co-author trailers.
4. Priority next tasks (from `TECHNICAL_DEBT.md`):
   - Wire persistent SQLite DB path in `unify-win-agent` + single-use invite consumption + `PinStore` persistence.
   - Implement real `unify-core` persistent init (`init_at_path`).
   - Add real `M14` / `M18` Windows adapter execution tests and clean up remaining Cargo warnings.
   - Wire Android `UnifyNotificationListener` live callback + persistent peer settings via `SharedPreferences`/DataStore.
