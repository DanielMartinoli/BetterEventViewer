# Third-party notices

BetterEventViewer's own source code is licensed under the MIT License. It is built with, and
contains, the third-party software listed here.

<!-- For maintainers: this file is shown in the app (Help > About > Licenses, rendered by
ui/src/dialogs/help.rs, which leaves out comments like this one and shows each "###" section
collapsed) and shipped in the MSIX package. ui/tests/notices.rs fails when a crate in
Cargo.lock is missing from it: add new dependencies here, with their license. -->

## Compiled into the executable

| Component | License | Copyright |
| --- | --- | --- |
| Rust standard library and runtime (`std`, `core`, `alloc`) | MIT OR Apache-2.0 | The Rust Project Contributors |
| `windows-core`, `windows-collections`, `windows-future`, `windows-link`, `windows-numerics`, `windows-reference`, `windows-result`, `windows-strings`, `windows-threading`, `windows-time`, `windows-sys`, `windows-targets`, and `windows_x86_64_msvc` and `windows_aarch64_msvc` (the import libraries for each architecture) ([windows-rs](https://github.com/microsoft/windows-rs)) | MIT OR Apache-2.0 | Microsoft Corporation |
| `winio-winui3`, `winio-windows-subset` ([winui3-rs](https://github.com/compio-rs/winui3-rs)): Rust bindings for the Windows App SDK and Windows APIs | MIT | Alovchin91, Berrysoft |
| Microsoft Visual C++ runtime (start-up and support code, linked in statically) | Microsoft Visual Studio license terms, which permit distributing it as part of an application | Microsoft Corporation |

Where a component offers a choice of licenses, BetterEventViewer uses it under the MIT License.
The Visual C++ runtime is not covered by BetterEventViewer's MIT License. The Universal C
Runtime it calls is part of Windows and is not distributed with the app.

## Used to build, not part of the executable

| Component | License | Copyright |
| --- | --- | --- |
| `windows-implement`, `windows-interface` (procedural macros of windows-rs) | MIT OR Apache-2.0 | Microsoft Corporation |
| `proc-macro2`, `quote`, `syn` | MIT OR Apache-2.0 | David Tolnay and contributors |
| `unicode-ident` | (MIT OR Apache-2.0) AND Unicode-3.0 | David Tolnay; Unicode, Inc. |
| Other target variants in `Cargo.lock`, for platforms the app is not built for (`windows_aarch64_gnullvm`, `windows_i686_gnu`, `windows_i686_gnullvm`, `windows_i686_msvc`, `windows_x86_64_gnu`, `windows_x86_64_gnullvm`) | MIT OR Apache-2.0 | Microsoft Corporation |

## In the MSIX package only

The MSIX package contains the **Windows App SDK runtime**
(WinUI 3, Foundation, InteractiveExperiences and DWriteCore), copyright (c) Microsoft
Corporation. These files are not covered by BetterEventViewer's MIT License: they are
distributed unmodified under the *Microsoft Software License Terms – Microsoft Windows App
SDK*, which permit redistributing them with an application. The terms and Microsoft's own
third-party notices are in the package as `WindowsAppSDK-LICENSE.txt` and
`WindowsAppSDK-NOTICE.txt`. By using the packaged app you agree to those terms for those files.

BetterEventViewer is not affiliated with or endorsed by Microsoft. Windows and Copilot are
trademarks of the Microsoft group of companies.

## License texts

### The MIT License

The MIT-licensed components above are used under these terms, with the copyright notices in
the tables:

Permission is hereby granted, free of charge, to any person obtaining a copy of this software
and associated documentation files (the "Software"), to deal in the Software without
restriction, including without limitation the rights to use, copy, modify, merge, publish,
distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING
BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

### The Unicode License v3 (unicode-ident's data tables)

Copyright © 1991-2023 Unicode, Inc. Permission is hereby granted, free of charge, to any person
obtaining a copy of data files and any associated documentation (the "Data Files") or software
and any associated documentation (the "Software") to deal in the Data Files or Software without
restriction, including without limitation the rights to use, copy, modify, merge, publish,
distribute, and/or sell copies of the Data Files or Software, and to permit persons to whom the
Data Files or Software are furnished to do so, provided that either (a) this copyright and
permission notice appear with all copies of the Data Files or Software, or (b) this copyright
and permission notice appear in associated Documentation.

THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT OF THIRD PARTY RIGHTS. IN NO EVENT SHALL THE COPYRIGHT
HOLDER OR HOLDERS INCLUDED IN THIS NOTICE BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR
CONSEQUENTIAL DAMAGES, OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS,
WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF OR IN
CONNECTION WITH THE USE OR PERFORMANCE OF THE DATA FILES OR SOFTWARE.

Except as contained in this notice, the name of a copyright holder shall not be used in
advertising or otherwise to promote the sale, use or other dealings in these Data Files or
Software without prior written authorization of the copyright holder.
