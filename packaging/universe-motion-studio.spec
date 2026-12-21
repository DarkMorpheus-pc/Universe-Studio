Name:           universe-motion-studio
Version:        0.1.0
Release:        7%{?dist}
Summary:        Universe Motion Studio (Blaze Studio) — BlazeOS Yerel IDE

License:        MIT
URL:            https://github.com/DarkMorpheus-pc/Universe-Studio
Source0:        universe-studio-tauri
Source1:        com.blazeos.universemotionstudio.desktop
Source2:        icon.png
Source3:        LICENSE

Requires:       webkit2gtk4.1
Requires:       gtk3
Requires:       git

%global debug_package %{nil}

%description
Universe Motion Studio (Blaze Studio), Rust + Tauri 2 + Monaco Editor +
Tree-sitter + LSP + GDB/MI + BlazeAI Motion mimarisi uzerine kurulu,
cevrimdisi oncelikli ve cok dilli yerel gelistirme ortamidir.

%prep
cp -p %{SOURCE3} .

%install
install -Dm0755 %{SOURCE0} %{buildroot}%{_bindir}/universe-motion-studio
install -Dm0644 %{SOURCE1} %{buildroot}%{_datadir}/applications/com.blazeos.universemotionstudio.desktop
install -Dm0644 %{SOURCE2} %{buildroot}%{_datadir}/icons/hicolor/512x512/apps/com.blazeos.universemotionstudio.png

%files
%license LICENSE
%{_bindir}/universe-motion-studio
%{_datadir}/applications/com.blazeos.universemotionstudio.desktop
%{_datadir}/icons/hicolor/512x512/apps/com.blazeos.universemotionstudio.png

%changelog
* Mon Dec 21 2026 Universe Motion Studio Contributors - 0.1.0-7
- Add full-pane live browser preview with overlay buffers, device modes, inspect-to-line, console drawer, freeform save guard, and Monaco Dosyalarda sec asset picker
- Remap C compiler file/macro prefixes (CFLAGS) alongside RUSTFLAGS for zero host build path leakage

* Fri Dec 18 2026 Universe Motion Studio Contributors - 0.1.0-6
- Enforce strict Tauri WebView CSP with SHA-256 preview script pinning, strip release binary, and remap build paths

* Wed Dec 16 2026 Universe Motion Studio Contributors - 0.1.0-4
- Add comprehensive VS Code/Android Studio menus, Save As, Workspace Search/Replace, Extensions Catalog, and Smart HTTP Web Browser Runner

* Wed Dec 16 2026 Universe Motion Studio Contributors - 0.1.0-1
- Initial BlazeOS / Fedora RPM release (Stages 0-7)
