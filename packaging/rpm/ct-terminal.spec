%global debug_package %{nil}

Name:           ct-terminal
Version:        %{app_version}
Release:        1%{?dist}
Summary:        GPU-accelerated native Rust multi-pane developer terminal & workspace
License:        MIT
URL:            https://github.com/congthang/ct-terminal

Requires:       vulkan-loader
Requires:       libwayland-client
Requires:       libxkbcommon
Requires:       libxkbcommon-x11
Requires:       libxcb
Requires:       fontconfig
Requires:       xdg-utils

%description
ct-terminal is a GPU-accelerated, native Rust GPUI multi-pane developer
terminal and workspace with embedded JetBrains Mono + Nerd Font symbols,
Files, Git, Terminal, Tasks, Docker, Ports, Review, Agents, and Settings views.

%install
install -D -m 0755 "%{bin_path}" "%{buildroot}%{_bindir}/ct-terminal"
install -D -m 0755 "%{runtime_bin_path}" "%{buildroot}%{_bindir}/ct-runtime"
install -D -m 0755 "%{mcp_bin_path}" "%{buildroot}%{_bindir}/ct-context-mcp"
install -D -m 0644 "%{desktop_path}" "%{buildroot}%{_datadir}/applications/com.congthang.ct-terminal.desktop"
install -D -m 0644 "%{icon_path}" "%{buildroot}%{_datadir}/icons/hicolor/512x512/apps/ct-terminal.png"

%files
%{_bindir}/ct-terminal
%{_bindir}/ct-runtime
%{_bindir}/ct-context-mcp
%{_datadir}/applications/com.congthang.ct-terminal.desktop
%{_datadir}/icons/hicolor/512x512/apps/ct-terminal.png

%changelog
* Wed Dec 16 2026 Cong Thang IT <23dh113302@st.huflit.edu.vn> - 0.1.0-1
- Initial pure-Rust GPUI release with all 10 views (Home, Files, Git, Terminal, Tasks, Docker, Ports, Review, Agents, Menu)
