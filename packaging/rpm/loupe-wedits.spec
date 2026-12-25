Name:           loupe-wedits
Version:        51.2
Release:        2%{?dist}
Summary:        GNOME Image Viewer (Loupe) fork with Adjust, Markup, Color, and Export tools

License:        GPL-3.0-or-later
URL:            https://github.com/creamylava/loupe-wedits
Source0:        %{name}-%{version}.tar.gz

BuildRequires:  cargo
BuildRequires:  rustc >= 1.93
BuildRequires:  gcc
BuildRequires:  meson >= 0.59.0
BuildRequires:  ninja-build
BuildRequires:  pkg-config
BuildRequires:  itstool
BuildRequires:  gettext
BuildRequires:  desktop-file-utils
BuildRequires:  libappstream-glib
BuildRequires:  pkgconfig(gtk4) >= 4.16.0
BuildRequires:  pkgconfig(libadwaita-1) >= 1.8.0
BuildRequires:  pkgconfig(gweather4) >= 4.0.0
BuildRequires:  pkgconfig(libseccomp) >= 2.5.0
BuildRequires:  pkgconfig(cairo)
BuildRequires:  pkgconfig(cairo-gobject)
BuildRequires:  pkgconfig(pango)
BuildRequires:  pkgconfig(glycin-2)

Requires:       glycin-loaders
Requires:       hicolor-icon-theme

%description
Loupe WEdits is a forked edition of GNOME Image Viewer (Loupe) 51.2 that adds
a unified Adjust / Markup / Color editing sidebar, vector annotation tools with
Photoshop-style move/resize selection, real pixelation redaction, pinned exact
color picker, freeform straightening, filter presets with custom saved presets,
Resize & Export options, and Copy Edited Image (Ctrl+Shift+C).

%prep
%autosetup -n %{name}-%{version}

%build
%meson -Dprofile=release -Dx11=disabled
%meson_build

%install
%meson_install
%find_lang %{name} --with-gnome

%check
desktop-file-validate %{buildroot}%{_datadir}/applications/org.gnome.LoupeWedits.desktop || true

%files -f %{name}.lang
%license COPYING.md
%doc README.md
%{_bindir}/loupe-wedits
%{_datadir}/applications/org.gnome.LoupeWedits.desktop
%{_datadir}/dbus-1/services/org.gnome.LoupeWedits.service
%{_datadir}/glib-2.0/schemas/org.gnome.LoupeWedits.gschema.xml
%{_datadir}/icons/hicolor/scalable/apps/org.gnome.LoupeWedits.svg
%{_datadir}/icons/hicolor/symbolic/apps/org.gnome.LoupeWedits-symbolic.svg
%{_datadir}/metainfo/org.gnome.LoupeWedits.metainfo.xml

%changelog
* Fri Dec 25 2026 Loupe WEdits Contributors - 51.2-2
- Set display application name back to Image Viewer (keep loupe-wedits as package name)

* Fri Dec 25 2026 Loupe WEdits Contributors - 51.2-1
- Initial RPM package for loupe-wedits 51.2
