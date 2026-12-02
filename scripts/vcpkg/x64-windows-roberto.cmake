# Static libraries with the shared C runtime (/MD), as Rust links on Windows;
# release builds only (Rust links the release runtime in debug builds too).
set(VCPKG_TARGET_ARCHITECTURE x64)
set(VCPKG_CRT_LINKAGE dynamic)
set(VCPKG_LIBRARY_LINKAGE static)
set(VCPKG_BUILD_TYPE release)
