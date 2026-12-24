# Third-party licenses

This document covers the third-party Rust crates used by `icloud_base_index_fix`
(version 1.3.0) as normal (non-dev, non-build) dependencies on macOS targets.

Scope and source:
- Metadata: `cargo metadata --filter-platform` for `aarch64-apple-darwin` and
  `x86_64-apple-darwin` (normal dependencies).
- Both macOS targets resolve to the same 31 third-party crates listed below.
- The root package `icloud_base_index_fix` is excluded.
- License texts are included verbatim from files found in each crate's local cargo
  registry source directory (`src_path` / manifest directory from cargo metadata).

## License compliance check

No crate has a licence outside MIT, Apache-2.0, BSD, ISC, Zlib, Unicode, or Unlicense.
All 31 crates use one of: MIT; MIT OR Apache-2.0; Zlib OR Apache-2.0 OR MIT.

## Crates with no license text file in the published crate package

The following 29 crates (all from the madsmtm/objc2 project) do not contain a
LICENSE, LICENSE-MIT, LICENSE-APACHE, LICENSE-ZLIB, COPYING, or NOTICE file in
their published crate package source. Their README.md files declare the license via
a badge but do not include the full license text. The applicable license texts are
provided in the Appendix (MIT and Apache-2.0 texts are verbatim from bitflags/libc
crate package files in this same registry; the Zlib text is verbatim from
foldhash-0.2.0/LICENSE in this same local cargo registry because none of the 31
crates ship a Zlib license file):
- block2 0.6.2 (MIT)
- dispatch2 0.3.1 (Zlib OR Apache-2.0 OR MIT)
- objc2 0.6.5 (MIT)
- objc2-app-kit 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-av-foundation 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-cloud-kit 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-contacts 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-core-audio 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-core-audio-types 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-core-data 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-core-foundation 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-core-graphics 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-core-image 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-core-location 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-core-media 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-core-services 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-core-text 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-core-video 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-encode 4.1.0 (MIT)
- objc2-event-kit 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-foundation 0.3.2 (MIT)
- objc2-image-io 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-io-surface 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-map-kit 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-metal 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-photos 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-quartz-core 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-security 0.3.2 (Zlib OR Apache-2.0 OR MIT)
- objc2-service-management 0.3.2 (Zlib OR Apache-2.0 OR MIT)

Crates with license files in the package: bitflags 2.13.2, libc 0.2.192.

## Per-crate notices

### bitflags 2.13.2

- Name: bitflags
- Version: 2.13.2
- License (metadata): MIT OR Apache-2.0
- Repository: https://github.com/bitflags/bitflags
- Copyright notice (from crate license files):
  - `LICENSE-MIT`: Copyright (c) 2014 The Rust Project Developers
- License files in crate package: `LICENSE-APACHE`, `LICENSE-MIT`

#### bitflags 2.13.2 -- `LICENSE-APACHE` (verbatim)

```text
                              Apache License
                        Version 2.0, January 2004
                     http://www.apache.org/licenses/

TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION

1. Definitions.

   "License" shall mean the terms and conditions for use, reproduction,
   and distribution as defined by Sections 1 through 9 of this document.

   "Licensor" shall mean the copyright owner or entity authorized by
   the copyright owner that is granting the License.

   "Legal Entity" shall mean the union of the acting entity and all
   other entities that control, are controlled by, or are under common
   control with that entity. For the purposes of this definition,
   "control" means (i) the power, direct or indirect, to cause the
   direction or management of such entity, whether by contract or
   otherwise, or (ii) ownership of fifty percent (50%) or more of the
   outstanding shares, or (iii) beneficial ownership of such entity.

   "You" (or "Your") shall mean an individual or Legal Entity
   exercising permissions granted by this License.

   "Source" form shall mean the preferred form for making modifications,
   including but not limited to software source code, documentation
   source, and configuration files.

   "Object" form shall mean any form resulting from mechanical
   transformation or translation of a Source form, including but
   not limited to compiled object code, generated documentation,
   and conversions to other media types.

   "Work" shall mean the work of authorship, whether in Source or
   Object form, made available under the License, as indicated by a
   copyright notice that is included in or attached to the work
   (an example is provided in the Appendix below).

   "Derivative Works" shall mean any work, whether in Source or Object
   form, that is based on (or derived from) the Work and for which the
   editorial revisions, annotations, elaborations, or other modifications
   represent, as a whole, an original work of authorship. For the purposes
   of this License, Derivative Works shall not include works that remain
   separable from, or merely link (or bind by name) to the interfaces of,
   the Work and Derivative Works thereof.

   "Contribution" shall mean any work of authorship, including
   the original version of the Work and any modifications or additions
   to that Work or Derivative Works thereof, that is intentionally
   submitted to Licensor for inclusion in the Work by the copyright owner
   or by an individual or Legal Entity authorized to submit on behalf of
   the copyright owner. For the purposes of this definition, "submitted"
   means any form of electronic, verbal, or written communication sent
   to the Licensor or its representatives, including but not limited to
   communication on electronic mailing lists, source code control systems,
   and issue tracking systems that are managed by, or on behalf of, the
   Licensor for the purpose of discussing and improving the Work, but
   excluding communication that is conspicuously marked or otherwise
   designated in writing by the copyright owner as "Not a Contribution."

   "Contributor" shall mean Licensor and any individual or Legal Entity
   on behalf of whom a Contribution has been received by Licensor and
   subsequently incorporated within the Work.

2. Grant of Copyright License. Subject to the terms and conditions of
   this License, each Contributor hereby grants to You a perpetual,
   worldwide, non-exclusive, no-charge, royalty-free, irrevocable
   copyright license to reproduce, prepare Derivative Works of,
   publicly display, publicly perform, sublicense, and distribute the
   Work and such Derivative Works in Source or Object form.

3. Grant of Patent License. Subject to the terms and conditions of
   this License, each Contributor hereby grants to You a perpetual,
   worldwide, non-exclusive, no-charge, royalty-free, irrevocable
   (except as stated in this section) patent license to make, have made,
   use, offer to sell, sell, import, and otherwise transfer the Work,
   where such license applies only to those patent claims licensable
   by such Contributor that are necessarily infringed by their
   Contribution(s) alone or by combination of their Contribution(s)
   with the Work to which such Contribution(s) was submitted. If You
   institute patent litigation against any entity (including a
   cross-claim or counterclaim in a lawsuit) alleging that the Work
   or a Contribution incorporated within the Work constitutes direct
   or contributory patent infringement, then any patent licenses
   granted to You under this License for that Work shall terminate
   as of the date such litigation is filed.

4. Redistribution. You may reproduce and distribute copies of the
   Work or Derivative Works thereof in any medium, with or without
   modifications, and in Source or Object form, provided that You
   meet the following conditions:

   (a) You must give any other recipients of the Work or
       Derivative Works a copy of this License; and

   (b) You must cause any modified files to carry prominent notices
       stating that You changed the files; and

   (c) You must retain, in the Source form of any Derivative Works
       that You distribute, all copyright, patent, trademark, and
       attribution notices from the Source form of the Work,
       excluding those notices that do not pertain to any part of
       the Derivative Works; and

   (d) If the Work includes a "NOTICE" text file as part of its
       distribution, then any Derivative Works that You distribute must
       include a readable copy of the attribution notices contained
       within such NOTICE file, excluding those notices that do not
       pertain to any part of the Derivative Works, in at least one
       of the following places: within a NOTICE text file distributed
       as part of the Derivative Works; within the Source form or
       documentation, if provided along with the Derivative Works; or,
       within a display generated by the Derivative Works, if and
       wherever such third-party notices normally appear. The contents
       of the NOTICE file are for informational purposes only and
       do not modify the License. You may add Your own attribution
       notices within Derivative Works that You distribute, alongside
       or as an addendum to the NOTICE text from the Work, provided
       that such additional attribution notices cannot be construed
       as modifying the License.

   You may add Your own copyright statement to Your modifications and
   may provide additional or different license terms and conditions
   for use, reproduction, or distribution of Your modifications, or
   for any such Derivative Works as a whole, provided Your use,
   reproduction, and distribution of the Work otherwise complies with
   the conditions stated in this License.

5. Submission of Contributions. Unless You explicitly state otherwise,
   any Contribution intentionally submitted for inclusion in the Work
   by You to the Licensor shall be under the terms and conditions of
   this License, without any additional terms or conditions.
   Notwithstanding the above, nothing herein shall supersede or modify
   the terms of any separate license agreement you may have executed
   with Licensor regarding such Contributions.

6. Trademarks. This License does not grant permission to use the trade
   names, trademarks, service marks, or product names of the Licensor,
   except as required for reasonable and customary use in describing the
   origin of the Work and reproducing the content of the NOTICE file.

7. Disclaimer of Warranty. Unless required by applicable law or
   agreed to in writing, Licensor provides the Work (and each
   Contributor provides its Contributions) on an "AS IS" BASIS,
   WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or
   implied, including, without limitation, any warranties or conditions
   of TITLE, NON-INFRINGEMENT, MERCHANTABILITY, or FITNESS FOR A
   PARTICULAR PURPOSE. You are solely responsible for determining the
   appropriateness of using or redistributing the Work and assume any
   risks associated with Your exercise of permissions under this License.

8. Limitation of Liability. In no event and under no legal theory,
   whether in tort (including negligence), contract, or otherwise,
   unless required by applicable law (such as deliberate and grossly
   negligent acts) or agreed to in writing, shall any Contributor be
   liable to You for damages, including any direct, indirect, special,
   incidental, or consequential damages of any character arising as a
   result of this License or out of the use or inability to use the
   Work (including but not limited to damages for loss of goodwill,
   work stoppage, computer failure or malfunction, or any and all
   other commercial damages or losses), even if such Contributor
   has been advised of the possibility of such damages.

9. Accepting Warranty or Additional Liability. While redistributing
   the Work or Derivative Works thereof, You may choose to offer,
   and charge a fee for, acceptance of support, warranty, indemnity,
   or other liability obligations and/or rights consistent with this
   License. However, in accepting such obligations, You may act only
   on Your own behalf and on Your sole responsibility, not on behalf
   of any other Contributor, and only if You agree to indemnify,
   defend, and hold each Contributor harmless for any liability
   incurred by, or claims asserted against, such Contributor by reason
   of your accepting any such warranty or additional liability.

END OF TERMS AND CONDITIONS

APPENDIX: How to apply the Apache License to your work.

   To apply the Apache License to your work, attach the following
   boilerplate notice, with the fields enclosed by brackets "[]"
   replaced with your own identifying information. (Don't include
   the brackets!)  The text should be enclosed in the appropriate
   comment syntax for the file format. We also recommend that a
   file or class name and description of purpose be included on the
   same "printed page" as the copyright notice for easier
   identification within third-party archives.

Copyright [yyyy] [name of copyright owner]

Licensed under the Apache License, Version 2.0 (the "License");
you may not use this file except in compliance with the License.
You may obtain a copy of the License at

	http://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software
distributed under the License is distributed on an "AS IS" BASIS,
WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
See the License for the specific language governing permissions and
limitations under the License.
```

#### bitflags 2.13.2 -- `LICENSE-MIT` (verbatim)

```text
Copyright (c) 2014 The Rust Project Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### block2 0.6.2

- Name: block2
- Version: 0.6.2
- License (metadata): MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata (from cargo metadata / Cargo.toml in crate package):
  - Mads Marquart <mads@marquart.dk>
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)

### dispatch2 0.3.1

- Name: dispatch2
- Version: 0.3.1
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata (from cargo metadata / Cargo.toml in crate package):
  - Mads Marquart <mads@marquart.dk>
  - Mary <mary@mary.zone>
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### libc 0.2.192

- Name: libc
- Version: 0.2.192
- License (metadata): MIT OR Apache-2.0
- Repository: https://github.com/rust-lang/libc
- Copyright notice (from crate license files):
  - `LICENSE-MIT`: Copyright (c) The Rust Project Developers
- License files in crate package: `LICENSE-APACHE`, `LICENSE-MIT`

#### libc 0.2.192 -- `LICENSE-APACHE` (verbatim)

```text
                              Apache License
                        Version 2.0, January 2004
                     http://www.apache.org/licenses/

TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION

1. Definitions.

   "License" shall mean the terms and conditions for use, reproduction,
   and distribution as defined by Sections 1 through 9 of this document.

   "Licensor" shall mean the copyright owner or entity authorized by
   the copyright owner that is granting the License.

   "Legal Entity" shall mean the union of the acting entity and all
   other entities that control, are controlled by, or are under common
   control with that entity. For the purposes of this definition,
   "control" means (i) the power, direct or indirect, to cause the
   direction or management of such entity, whether by contract or
   otherwise, or (ii) ownership of fifty percent (50%) or more of the
   outstanding shares, or (iii) beneficial ownership of such entity.

   "You" (or "Your") shall mean an individual or Legal Entity
   exercising permissions granted by this License.

   "Source" form shall mean the preferred form for making modifications,
   including but not limited to software source code, documentation
   source, and configuration files.

   "Object" form shall mean any form resulting from mechanical
   transformation or translation of a Source form, including but
   not limited to compiled object code, generated documentation,
   and conversions to other media types.

   "Work" shall mean the work of authorship, whether in Source or
   Object form, made available under the License, as indicated by a
   copyright notice that is included in or attached to the work
   (an example is provided in the Appendix below).

   "Derivative Works" shall mean any work, whether in Source or Object
   form, that is based on (or derived from) the Work and for which the
   editorial revisions, annotations, elaborations, or other modifications
   represent, as a whole, an original work of authorship. For the purposes
   of this License, Derivative Works shall not include works that remain
   separable from, or merely link (or bind by name) to the interfaces of,
   the Work and Derivative Works thereof.

   "Contribution" shall mean any work of authorship, including
   the original version of the Work and any modifications or additions
   to that Work or Derivative Works thereof, that is intentionally
   submitted to Licensor for inclusion in the Work by the copyright owner
   or by an individual or Legal Entity authorized to submit on behalf of
   the copyright owner. For the purposes of this definition, "submitted"
   means any form of electronic, verbal, or written communication sent
   to the Licensor or its representatives, including but not limited to
   communication on electronic mailing lists, source code control systems,
   and issue tracking systems that are managed by, or on behalf of, the
   Licensor for the purpose of discussing and improving the Work, but
   excluding communication that is conspicuously marked or otherwise
   designated in writing by the copyright owner as "Not a Contribution."

   "Contributor" shall mean Licensor and any individual or Legal Entity
   on behalf of whom a Contribution has been received by Licensor and
   subsequently incorporated within the Work.

2. Grant of Copyright License. Subject to the terms and conditions of
   this License, each Contributor hereby grants to You a perpetual,
   worldwide, non-exclusive, no-charge, royalty-free, irrevocable
   copyright license to reproduce, prepare Derivative Works of,
   publicly display, publicly perform, sublicense, and distribute the
   Work and such Derivative Works in Source or Object form.

3. Grant of Patent License. Subject to the terms and conditions of
   this License, each Contributor hereby grants to You a perpetual,
   worldwide, non-exclusive, no-charge, royalty-free, irrevocable
   (except as stated in this section) patent license to make, have made,
   use, offer to sell, sell, import, and otherwise transfer the Work,
   where such license applies only to those patent claims licensable
   by such Contributor that are necessarily infringed by their
   Contribution(s) alone or by combination of their Contribution(s)
   with the Work to which such Contribution(s) was submitted. If You
   institute patent litigation against any entity (including a
   cross-claim or counterclaim in a lawsuit) alleging that the Work
   or a Contribution incorporated within the Work constitutes direct
   or contributory patent infringement, then any patent licenses
   granted to You under this License for that Work shall terminate
   as of the date such litigation is filed.

4. Redistribution. You may reproduce and distribute copies of the
   Work or Derivative Works thereof in any medium, with or without
   modifications, and in Source or Object form, provided that You
   meet the following conditions:

   (a) You must give any other recipients of the Work or
       Derivative Works a copy of this License; and

   (b) You must cause any modified files to carry prominent notices
       stating that You changed the files; and

   (c) You must retain, in the Source form of any Derivative Works
       that You distribute, all copyright, patent, trademark, and
       attribution notices from the Source form of the Work,
       excluding those notices that do not pertain to any part of
       the Derivative Works; and

   (d) If the Work includes a "NOTICE" text file as part of its
       distribution, then any Derivative Works that You distribute must
       include a readable copy of the attribution notices contained
       within such NOTICE file, excluding those notices that do not
       pertain to any part of the Derivative Works, in at least one
       of the following places: within a NOTICE text file distributed
       as part of the Derivative Works; within the Source form or
       documentation, if provided along with the Derivative Works; or,
       within a display generated by the Derivative Works, if and
       wherever such third-party notices normally appear. The contents
       of the NOTICE file are for informational purposes only and
       do not modify the License. You may add Your own attribution
       notices within Derivative Works that You distribute, alongside
       or as an addendum to the NOTICE text from the Work, provided
       that such additional attribution notices cannot be construed
       as modifying the License.

   You may add Your own copyright statement to Your modifications and
   may provide additional or different license terms and conditions
   for use, reproduction, or distribution of Your modifications, or
   for any such Derivative Works as a whole, provided Your use,
   reproduction, and distribution of the Work otherwise complies with
   the conditions stated in this License.

5. Submission of Contributions. Unless You explicitly state otherwise,
   any Contribution intentionally submitted for inclusion in the Work
   by You to the Licensor shall be under the terms and conditions of
   this License, without any additional terms or conditions.
   Notwithstanding the above, nothing herein shall supersede or modify
   the terms of any separate license agreement you may have executed
   with Licensor regarding such Contributions.

6. Trademarks. This License does not grant permission to use the trade
   names, trademarks, service marks, or product names of the Licensor,
   except as required for reasonable and customary use in describing the
   origin of the Work and reproducing the content of the NOTICE file.

7. Disclaimer of Warranty. Unless required by applicable law or
   agreed to in writing, Licensor provides the Work (and each
   Contributor provides its Contributions) on an "AS IS" BASIS,
   WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or
   implied, including, without limitation, any warranties or conditions
   of TITLE, NON-INFRINGEMENT, MERCHANTABILITY, or FITNESS FOR A
   PARTICULAR PURPOSE. You are solely responsible for determining the
   appropriateness of using or redistributing the Work and assume any
   risks associated with Your exercise of permissions under this License.

8. Limitation of Liability. In no event and under no legal theory,
   whether in tort (including negligence), contract, or otherwise,
   unless required by applicable law (such as deliberate and grossly
   negligent acts) or agreed to in writing, shall any Contributor be
   liable to You for damages, including any direct, indirect, special,
   incidental, or consequential damages of any character arising as a
   result of this License or out of the use or inability to use the
   Work (including but not limited to damages for loss of goodwill,
   work stoppage, computer failure or malfunction, or any and all
   other commercial damages or losses), even if such Contributor
   has been advised of the possibility of such damages.

9. Accepting Warranty or Additional Liability. While redistributing
   the Work or Derivative Works thereof, You may choose to offer,
   and charge a fee for, acceptance of support, warranty, indemnity,
   or other liability obligations and/or rights consistent with this
   License. However, in accepting such obligations, You may act only
   on Your own behalf and on Your sole responsibility, not on behalf
   of any other Contributor, and only if You agree to indemnify,
   defend, and hold each Contributor harmless for any liability
   incurred by, or claims asserted against, such Contributor by reason
   of your accepting any such warranty or additional liability.

END OF TERMS AND CONDITIONS
```

#### libc 0.2.192 -- `LICENSE-MIT` (verbatim)

```text
Copyright (c) The Rust Project Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### objc2 0.6.5

- Name: objc2
- Version: 0.6.5
- License (metadata): MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata (from cargo metadata / Cargo.toml in crate package):
  - Mads Marquart <mads@marquart.dk>
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)

### objc2-app-kit 0.3.2

- Name: objc2-app-kit
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-av-foundation 0.3.2

- Name: objc2-av-foundation
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-cloud-kit 0.3.2

- Name: objc2-cloud-kit
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-contacts 0.3.2

- Name: objc2-contacts
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-core-audio 0.3.2

- Name: objc2-core-audio
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-core-audio-types 0.3.2

- Name: objc2-core-audio-types
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-core-data 0.3.2

- Name: objc2-core-data
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-core-foundation 0.3.2

- Name: objc2-core-foundation
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-core-graphics 0.3.2

- Name: objc2-core-graphics
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-core-image 0.3.2

- Name: objc2-core-image
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-core-location 0.3.2

- Name: objc2-core-location
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-core-media 0.3.2

- Name: objc2-core-media
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-core-services 0.3.2

- Name: objc2-core-services
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-core-text 0.3.2

- Name: objc2-core-text
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-core-video 0.3.2

- Name: objc2-core-video
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-encode 4.1.0

- Name: objc2-encode
- Version: 4.1.0
- License (metadata): MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata (from cargo metadata / Cargo.toml in crate package):
  - Mads Marquart <mads@marquart.dk>
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/MIT/blue)](https://github.com/madsmtm/objc2/blob/master/LICENSE.txt)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)

### objc2-event-kit 0.3.2

- Name: objc2-event-kit
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-foundation 0.3.2

- Name: objc2-foundation
- Version: 0.3.2
- License (metadata): MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)

### objc2-image-io 0.3.2

- Name: objc2-image-io
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-io-surface 0.3.2

- Name: objc2-io-surface
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-map-kit 0.3.2

- Name: objc2-map-kit
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-metal 0.3.2

- Name: objc2-metal
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-photos 0.3.2

- Name: objc2-photos
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-quartz-core 0.3.2

- Name: objc2-quartz-core
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-security 0.3.2

- Name: objc2-security
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

### objc2-service-management 0.3.2

- Name: objc2-service-management
- Version: 0.3.2
- License (metadata): Zlib OR Apache-2.0 OR MIT
- Repository: https://github.com/madsmtm/objc2
- Copyright notice: no explicit copyright line found in crate package files.
- Author metadata: none present in crate package metadata.
- License files in crate package: none found (checked LICENSE*, COPYING*, NOTICE).
- README.md license declaration (crate file): `[![License](https://badgen.net/badge/license/Zlib%20OR%20Apache-2.0%20OR%20MIT/blue)](../../LICENSE.md)`
- Full license text in crate package: not present.

Applicable license texts (see Notes above about missing license files in this crate package):
- Appendix A (MIT license text, verbatim from bitflags-2.13.2/LICENSE-MIT)
- Appendix B (Apache License 2.0, verbatim from bitflags-2.13.2/LICENSE-APACHE)
- Appendix C (Zlib license text, verbatim from foldhash-0.2.0/LICENSE in local cargo registry; not from this crate's package)

## Appendix A: MIT License (verbatim from bitflags-2.13.2/LICENSE-MIT)

Source file: `bitflags-2.13.2/LICENSE-MIT` (local cargo registry).
Note: libc-0.2.192/LICENSE-MIT differs only in the copyright line (`Copyright (c) The Rust Project Developers` without year).
The libc-0.2.192/LICENSE-MIT text is included verbatim in the libc section above.

```text
Copyright (c) 2014 The Rust Project Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

## Appendix B: Apache License 2.0 (verbatim from bitflags-2.13.2/LICENSE-APACHE)

Source file: `bitflags-2.13.2/LICENSE-APACHE` (local cargo registry).
Note: libc-0.2.192/LICENSE-APACHE is also Apache License 2.0 but the file differs in formatting/length;
the libc-0.2.192/LICENSE-APACHE text is included verbatim in the libc section above.

```text
                              Apache License
                        Version 2.0, January 2004
                     http://www.apache.org/licenses/

TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION

1. Definitions.

   "License" shall mean the terms and conditions for use, reproduction,
   and distribution as defined by Sections 1 through 9 of this document.

   "Licensor" shall mean the copyright owner or entity authorized by
   the copyright owner that is granting the License.

   "Legal Entity" shall mean the union of the acting entity and all
   other entities that control, are controlled by, or are under common
   control with that entity. For the purposes of this definition,
   "control" means (i) the power, direct or indirect, to cause the
   direction or management of such entity, whether by contract or
   otherwise, or (ii) ownership of fifty percent (50%) or more of the
   outstanding shares, or (iii) beneficial ownership of such entity.

   "You" (or "Your") shall mean an individual or Legal Entity
   exercising permissions granted by this License.

   "Source" form shall mean the preferred form for making modifications,
   including but not limited to software source code, documentation
   source, and configuration files.

   "Object" form shall mean any form resulting from mechanical
   transformation or translation of a Source form, including but
   not limited to compiled object code, generated documentation,
   and conversions to other media types.

   "Work" shall mean the work of authorship, whether in Source or
   Object form, made available under the License, as indicated by a
   copyright notice that is included in or attached to the work
   (an example is provided in the Appendix below).

   "Derivative Works" shall mean any work, whether in Source or Object
   form, that is based on (or derived from) the Work and for which the
   editorial revisions, annotations, elaborations, or other modifications
   represent, as a whole, an original work of authorship. For the purposes
   of this License, Derivative Works shall not include works that remain
   separable from, or merely link (or bind by name) to the interfaces of,
   the Work and Derivative Works thereof.

   "Contribution" shall mean any work of authorship, including
   the original version of the Work and any modifications or additions
   to that Work or Derivative Works thereof, that is intentionally
   submitted to Licensor for inclusion in the Work by the copyright owner
   or by an individual or Legal Entity authorized to submit on behalf of
   the copyright owner. For the purposes of this definition, "submitted"
   means any form of electronic, verbal, or written communication sent
   to the Licensor or its representatives, including but not limited to
   communication on electronic mailing lists, source code control systems,
   and issue tracking systems that are managed by, or on behalf of, the
   Licensor for the purpose of discussing and improving the Work, but
   excluding communication that is conspicuously marked or otherwise
   designated in writing by the copyright owner as "Not a Contribution."

   "Contributor" shall mean Licensor and any individual or Legal Entity
   on behalf of whom a Contribution has been received by Licensor and
   subsequently incorporated within the Work.

2. Grant of Copyright License. Subject to the terms and conditions of
   this License, each Contributor hereby grants to You a perpetual,
   worldwide, non-exclusive, no-charge, royalty-free, irrevocable
   copyright license to reproduce, prepare Derivative Works of,
   publicly display, publicly perform, sublicense, and distribute the
   Work and such Derivative Works in Source or Object form.

3. Grant of Patent License. Subject to the terms and conditions of
   this License, each Contributor hereby grants to You a perpetual,
   worldwide, non-exclusive, no-charge, royalty-free, irrevocable
   (except as stated in this section) patent license to make, have made,
   use, offer to sell, sell, import, and otherwise transfer the Work,
   where such license applies only to those patent claims licensable
   by such Contributor that are necessarily infringed by their
   Contribution(s) alone or by combination of their Contribution(s)
   with the Work to which such Contribution(s) was submitted. If You
   institute patent litigation against any entity (including a
   cross-claim or counterclaim in a lawsuit) alleging that the Work
   or a Contribution incorporated within the Work constitutes direct
   or contributory patent infringement, then any patent licenses
   granted to You under this License for that Work shall terminate
   as of the date such litigation is filed.

4. Redistribution. You may reproduce and distribute copies of the
   Work or Derivative Works thereof in any medium, with or without
   modifications, and in Source or Object form, provided that You
   meet the following conditions:

   (a) You must give any other recipients of the Work or
       Derivative Works a copy of this License; and

   (b) You must cause any modified files to carry prominent notices
       stating that You changed the files; and

   (c) You must retain, in the Source form of any Derivative Works
       that You distribute, all copyright, patent, trademark, and
       attribution notices from the Source form of the Work,
       excluding those notices that do not pertain to any part of
       the Derivative Works; and

   (d) If the Work includes a "NOTICE" text file as part of its
       distribution, then any Derivative Works that You distribute must
       include a readable copy of the attribution notices contained
       within such NOTICE file, excluding those notices that do not
       pertain to any part of the Derivative Works, in at least one
       of the following places: within a NOTICE text file distributed
       as part of the Derivative Works; within the Source form or
       documentation, if provided along with the Derivative Works; or,
       within a display generated by the Derivative Works, if and
       wherever such third-party notices normally appear. The contents
       of the NOTICE file are for informational purposes only and
       do not modify the License. You may add Your own attribution
       notices within Derivative Works that You distribute, alongside
       or as an addendum to the NOTICE text from the Work, provided
       that such additional attribution notices cannot be construed
       as modifying the License.

   You may add Your own copyright statement to Your modifications and
   may provide additional or different license terms and conditions
   for use, reproduction, or distribution of Your modifications, or
   for any such Derivative Works as a whole, provided Your use,
   reproduction, and distribution of the Work otherwise complies with
   the conditions stated in this License.

5. Submission of Contributions. Unless You explicitly state otherwise,
   any Contribution intentionally submitted for inclusion in the Work
   by You to the Licensor shall be under the terms and conditions of
   this License, without any additional terms or conditions.
   Notwithstanding the above, nothing herein shall supersede or modify
   the terms of any separate license agreement you may have executed
   with Licensor regarding such Contributions.

6. Trademarks. This License does not grant permission to use the trade
   names, trademarks, service marks, or product names of the Licensor,
   except as required for reasonable and customary use in describing the
   origin of the Work and reproducing the content of the NOTICE file.

7. Disclaimer of Warranty. Unless required by applicable law or
   agreed to in writing, Licensor provides the Work (and each
   Contributor provides its Contributions) on an "AS IS" BASIS,
   WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or
   implied, including, without limitation, any warranties or conditions
   of TITLE, NON-INFRINGEMENT, MERCHANTABILITY, or FITNESS FOR A
   PARTICULAR PURPOSE. You are solely responsible for determining the
   appropriateness of using or redistributing the Work and assume any
   risks associated with Your exercise of permissions under this License.

8. Limitation of Liability. In no event and under no legal theory,
   whether in tort (including negligence), contract, or otherwise,
   unless required by applicable law (such as deliberate and grossly
   negligent acts) or agreed to in writing, shall any Contributor be
   liable to You for damages, including any direct, indirect, special,
   incidental, or consequential damages of any character arising as a
   result of this License or out of the use or inability to use the
   Work (including but not limited to damages for loss of goodwill,
   work stoppage, computer failure or malfunction, or any and all
   other commercial damages or losses), even if such Contributor
   has been advised of the possibility of such damages.

9. Accepting Warranty or Additional Liability. While redistributing
   the Work or Derivative Works thereof, You may choose to offer,
   and charge a fee for, acceptance of support, warranty, indemnity,
   or other liability obligations and/or rights consistent with this
   License. However, in accepting such obligations, You may act only
   on Your own behalf and on Your sole responsibility, not on behalf
   of any other Contributor, and only if You agree to indemnify,
   defend, and hold each Contributor harmless for any liability
   incurred by, or claims asserted against, such Contributor by reason
   of your accepting any such warranty or additional liability.

END OF TERMS AND CONDITIONS

APPENDIX: How to apply the Apache License to your work.

   To apply the Apache License to your work, attach the following
   boilerplate notice, with the fields enclosed by brackets "[]"
   replaced with your own identifying information. (Don't include
   the brackets!)  The text should be enclosed in the appropriate
   comment syntax for the file format. We also recommend that a
   file or class name and description of purpose be included on the
   same "printed page" as the copyright notice for easier
   identification within third-party archives.

Copyright [yyyy] [name of copyright owner]

Licensed under the Apache License, Version 2.0 (the "License");
you may not use this file except in compliance with the License.
You may obtain a copy of the License at

	http://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software
distributed under the License is distributed on an "AS IS" BASIS,
WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
See the License for the specific language governing permissions and
limitations under the License.
```

## Appendix C: Zlib License (reference text)

No crate among the 31 third-party normal dependencies ships a Zlib license file in its package source.
The 23 crates licensed `Zlib OR Apache-2.0 OR MIT` are from the madsmtm/objc2 project and contain no
LICENSE/COPYING/NOTICE file; their README.md files declare the license but do not include the full text.
The following Zlib license text is included as a reference from a local cargo registry file:
`foldhash-0.2.0/LICENSE (local cargo registry; no Zlib license file was present in any of the 31 crate packages)`.
This is not from those crates' own package files; it is provided so the Zlib option is fully documented.

```text
Copyright (c) 2024 Orson Peters

This software is provided 'as-is', without any express or implied warranty. In
no event will the authors be held liable for any damages arising from the use of
this software.

Permission is granted to anyone to use this software for any purpose, including
commercial applications, and to alter it and redistribute it freely, subject to
the following restrictions:

1. The origin of this software must not be misrepresented; you must not claim
    that you wrote the original software. If you use this software in a product,
    an acknowledgment in the product documentation would be appreciated but is
    not required.

2. Altered source versions must be plainly marked as such, and must not be
    misrepresented as being the original software.

3. This notice may not be removed or altered from any source distribution.
```

## Notes

- All 31 crates were confirmed present with the same name/version/license for both
  `aarch64-apple-darwin` and `x86_64-apple-darwin` (macOS targets).
- No crate has a licence outside MIT, Apache-2.0, BSD, ISC, Zlib, Unicode, or Unlicense.
- For the 29 madsmtm/objc2-project crates that ship no license file, the crate package
  source was inspected (LICENSE*, COPYING*, NOTICE, README.md). The README badge declares
  the license but the full license text is not present in the package. This is reported
  as a packaging gap; the upstream repository is https://github.com/madsmtm/objc2.
- This file is ASCII-only.

