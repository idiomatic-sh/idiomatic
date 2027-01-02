"""Pure crates.io manifest, SPDX, URL/IDNA, wildcard-semver, and packaged `.crate` tarball validators."""

from __future__ import annotations

import gzip
import ipaddress
import json
import posixpath
import re
import tarfile
import tomllib
import typing
import urllib.parse
from pathlib import Path

UNVERSIONED = "*"
MAX_CRATE_TARBALL_BYTES = 10 * 1024 * 1024
MAX_CRATE_UNPACKED_BYTES = 512 * 1024 * 1024
MAX_CRATE_ENTRIES = 30_000
MAX_CRATE_PATH_SEGMENT_BYTES, MAX_CRATE_PATH_BYTES = 255, 4096
MAX_UPLOAD_METADATA_BYTES = 1024 * 1024
MAX_KEYWORDS = MAX_CATEGORIES = 5
MAX_DESCRIPTION_BYTES, MAX_VERSION_CHARS = 1000, 150
MAX_FEATURES = MAX_DEPENDENCIES = 300
KEYWORD_PATTERN = re.compile(r"[A-Za-z0-9][A-Za-z0-9_+-]{0,19}")
ALIAS_PATTERN = re.compile(r"[A-Za-z_][A-Za-z0-9_-]{0,63}")
HOST_LABEL_PATTERN = re.compile(r"[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?")
NUMERIC_OR_HEX_LABEL = re.compile(r"(?:[0-9]+|0[xX][0-9A-Fa-f]*)")
STRICT_PORT_PATTERN = re.compile(
    r"(?:[1-9][0-9]{0,3}|[1-5][0-9]{4}|6[0-4][0-9]{3}|65[0-4][0-9]{2}|655[0-2][0-9]|6553[0-5])"
)
UNRESTRICTED_WILDCARD_PART = re.compile(r"(?:(?:>=|<=|[=^~><])\s*)?[*xX](?:\.[*xX0-9]+)*")
FORBIDDEN_PATH_CHARS = frozenset(':*?"<>|\\\ufeff')

_SPDX_LICENSE_TABLE = (
    "0BSD 3D-Slicer-1.0 AAL ADSL AFL-1.1 AFL-1.2 AFL-2.0 AFL-2.1 AFL-3.0 AGPL-1.0 AGPL-1.0-only AGPL-1.0-or-later "
    "AGPL-3.0 AGPL-3.0-only AGPL-3.0-or-later ALGLIB-Documentation AMD-newlib AMDPLPA AML AML-glslang AMPAS ANTLR-PD "
    "ANTLR-PD-fallback APAFML APL-1.0 APSL-1.0 APSL-1.1 APSL-1.2 APSL-2.0 ASWF-Digital-Assets-1.0 "
    "ASWF-Digital-Assets-1.1 Abstyles AdaCore-doc Adobe-2006 Adobe-Display-PostScript Adobe-Glyph Adobe-Utopia "
    "Advanced-Cryptics-Dictionary Afmparse Aladdin Apache-1.0 Apache-1.1 Apache-2.0 App-s2p Arphic-1999 Artistic-1.0 "
    "Artistic-1.0-Perl Artistic-1.0-cl8 Artistic-2.0 Artistic-dist Aspell-RU BOLA-1.1 BSD-1-Clause BSD-2-Clause "
    "BSD-2-Clause-Darwin BSD-2-Clause-FreeBSD BSD-2-Clause-NetBSD BSD-2-Clause-Patent BSD-2-Clause-Views "
    "BSD-2-Clause-first-lines BSD-2-Clause-pkgconf-disclaimer BSD-2-Clause-pos-unchanged BSD-3-Clause "
    "BSD-3-Clause-Attribution BSD-3-Clause-Clear BSD-3-Clause-HP BSD-3-Clause-LBNL BSD-3-Clause-Modification "
    "BSD-3-Clause-No-Military-License BSD-3-Clause-No-Nuclear-License BSD-3-Clause-No-Nuclear-License-2014 "
    "BSD-3-Clause-No-Nuclear-Warranty BSD-3-Clause-Open-MPI BSD-3-Clause-OpenWebUI BSD-3-Clause-Sun BSD-3-Clause-Tso "
    "BSD-3-Clause-acpica BSD-3-Clause-flex BSD-3-Clause-pos-unchanged BSD-4-Clause BSD-4-Clause-Shortened "
    "BSD-4-Clause-UC BSD-4.3RENO BSD-4.3TAHOE BSD-Advertising-Acknowledgement BSD-Attribution-HPND-disclaimer "
    "BSD-Inferno-Nettverk BSD-Mark-Modifications BSD-Protection BSD-Source-Code BSD-Source-Code-no-disclaimer "
    "BSD-Source-alt-GPL BSD-Source-beginning-file BSD-Systemics BSD-Systemics-W3Works BSD-ask-to-endorse BSL-1.0 "
    "BUSL-1.1 BaKoMa Baekmuk Bahyph Barr Beerware BitTorrent-1.0 BitTorrent-1.1 Bitstream-Charter Bitstream-Vera "
    "BlueOak-1.0.0 Boehm-GC Boehm-GC-without-fee Borceux Brian-Gladman-2-Clause Brian-Gladman-3-Clause "
    "Brian-Gladman-3-Clause-no-conversion Buddy Bugroff C-UDA-1.0 CAL-1.0 CAL-1.0-Combined-Work-Exception CAPEC-tou "
    "CATOSL-1.1 CC-BY-1.0 CC-BY-2.0 CC-BY-2.5 CC-BY-2.5-AU CC-BY-3.0 CC-BY-3.0-AT CC-BY-3.0-AU CC-BY-3.0-DE "
    "CC-BY-3.0-IGO CC-BY-3.0-NL CC-BY-3.0-US CC-BY-4.0 CC-BY-NC-1.0 CC-BY-NC-2.0 CC-BY-NC-2.5 CC-BY-NC-3.0 "
    "CC-BY-NC-3.0-DE CC-BY-NC-3.0-IGO CC-BY-NC-4.0 CC-BY-NC-ND-1.0 CC-BY-NC-ND-2.0 CC-BY-NC-ND-2.5 CC-BY-NC-ND-3.0 "
    "CC-BY-NC-ND-3.0-DE CC-BY-NC-ND-3.0-IGO CC-BY-NC-ND-4.0 CC-BY-NC-SA-1.0 CC-BY-NC-SA-2.0 CC-BY-NC-SA-2.0-DE "
    "CC-BY-NC-SA-2.0-FR CC-BY-NC-SA-2.0-UK CC-BY-NC-SA-2.5 CC-BY-NC-SA-3.0 CC-BY-NC-SA-3.0-DE CC-BY-NC-SA-3.0-IGO "
    "CC-BY-NC-SA-4.0 CC-BY-ND-1.0 CC-BY-ND-2.0 CC-BY-ND-2.5 CC-BY-ND-3.0 CC-BY-ND-3.0-DE CC-BY-ND-4.0 CC-BY-SA-1.0 "
    "CC-BY-SA-2.0 CC-BY-SA-2.0-UK CC-BY-SA-2.1-JP CC-BY-SA-2.5 CC-BY-SA-3.0 CC-BY-SA-3.0-AT CC-BY-SA-3.0-DE "
    "CC-BY-SA-3.0-IGO CC-BY-SA-4.0 CC-PDDC CC-PDM-1.0 CC-SA-1.0 CC0-1.0 CDDL-1.0 CDDL-1.1 CDL-1.0 CDLA-Permissive-1.0 "
    "CDLA-Permissive-2.0 CDLA-Sharing-1.0 CECILL-1.0 CECILL-1.1 CECILL-2.0 CECILL-2.1 CECILL-B CECILL-C CERN-OHL-1.1 "
    "CERN-OHL-1.2 CERN-OHL-P-2.0 CERN-OHL-S-2.0 CERN-OHL-W-2.0 CFITSIO CMU-Mach CMU-Mach-nodoc CNRI-Jython CNRI-Python "
    "CNRI-Python-GPL-Compatible COIL-1.0 CPAL-1.0 CPL-1.0 CPOL-1.02 CUA-OPL-1.0 Caldera Caldera-no-preamble Catharon "
    "ClArtistic Clips Community-Spec-1.0 Condor-1.1 Cornell-Lossless-JPEG Cronyx Crossword CryptoSwift CrystalStacker "
    "Cube D-FSL-1.0 DEC-3-Clause DL-DE-BY-2.0 DL-DE-ZERO-2.0 DOC DRL-1.0 DRL-1.1 DSDP DocBook-DTD DocBook-Schema "
    "DocBook-Stylesheet DocBook-XML Dotseqn ECL-1.0 ECL-2.0 EFL-1.0 EFL-2.0 EPICS EPL-1.0 EPL-2.0 "
    "ESA-PL-permissive-2.4 ESA-PL-strong-copyleft-2.4 ESA-PL-weak-copyleft-2.4 EUDatagrid EUPL-1.0 EUPL-1.1 EUPL-1.2 "
    "Elastic-2.0 Entessa ErlPL-1.1 Eurosym FBM FDK-AAC FDK-MPEG-H FSFAP FSFAP-no-warranty-disclaimer FSFUL FSFULLR "
    "FSFULLRSD FSFULLRWD FSL-1.1-ALv2 FSL-1.1-MIT FTL Fair Ferguson-Twofish Frameworx-1.0 FreeBSD-DOC FreeImage "
    "Furuseth GCR-docs GD GFDL-1.1 GFDL-1.1-invariants-only GFDL-1.1-invariants-or-later GFDL-1.1-no-invariants-only "
    "GFDL-1.1-no-invariants-or-later GFDL-1.1-only GFDL-1.1-or-later GFDL-1.2 GFDL-1.2-invariants-only "
    "GFDL-1.2-invariants-or-later GFDL-1.2-no-invariants-only GFDL-1.2-no-invariants-or-later GFDL-1.2-only "
    "GFDL-1.2-or-later GFDL-1.3 GFDL-1.3-invariants-only GFDL-1.3-invariants-or-later GFDL-1.3-no-invariants-only "
    "GFDL-1.3-no-invariants-or-later GFDL-1.3-only GFDL-1.3-or-later GL2PS GLWTPL GPL-1.0 GPL-1.0-only "
    "GPL-1.0-or-later GPL-2.0 GPL-2.0-only GPL-2.0-or-later GPL-2.0-with-GCC-exception GPL-2.0-with-autoconf-exception "
    "GPL-2.0-with-bison-exception GPL-2.0-with-classpath-exception GPL-2.0-with-font-exception GPL-3.0 GPL-3.0-only "
    "GPL-3.0-or-later GPL-3.0-with-GCC-exception GPL-3.0-with-autoconf-exception Game-Programming-Gems Giftware Glide "
    "Glulxe Graphics-Gems Gutmann HDF5 HIDAPI HP-1986 HP-1989 HPND HPND-DEC HPND-Fenneberg-Livingston HPND-INRIA-IMAG "
    "HPND-Intel HPND-Kevlin-Henney HPND-MIT-disclaimer HPND-Markus-Kuhn HPND-Netrek HPND-Pbmplus HPND-SMC HPND-UC "
    "HPND-UC-export-US HPND-X11 HPND-doc HPND-doc-sell HPND-export-US HPND-export-US-acknowledgement "
    "HPND-export-US-modify HPND-export2-US HPND-merchantability-variant HPND-sell-MIT-disclaimer-xserver "
    "HPND-sell-regexpr HPND-sell-variant HPND-sell-variant-MIT-disclaimer HPND-sell-variant-MIT-disclaimer-rev "
    "HPND-sell-variant-critical-systems HTMLTIDY HaskellReport Hippocratic-2.1 Hippocratic-3.0-core IBM-pibs ICU "
    "IEC-Code-Components-EULA IJG IJG-short IPA IPL-1.0 ISC ISC-Veillard ISO-permission ImageMagick Imlib2 Info-ZIP "
    "Informatica Inner-Net-2.0 InnoSetup Intel Intel-ACPI Interbase-1.0 JPL-image JPNIC JSON Jam JasPer-2.0 Kastrup "
    "Kazlib Knuth-CTAN LAL-1.2 LAL-1.3 LGPL-2.0 LGPL-2.0-only LGPL-2.0-or-later LGPL-2.1 LGPL-2.1-only "
    "LGPL-2.1-or-later LGPL-3.0 LGPL-3.0-only LGPL-3.0-or-later LGPLLR LOOP LPD-document LPL-1.0 LPL-1.02 LPPL-1.0 "
    "LPPL-1.1 LPPL-1.2 LPPL-1.3a LPPL-1.3c LZMA-SDK-9.11-to-9.20 LZMA-SDK-9.22 Latex2e Latex2e-translated-notice "
    "Leptonica LiLiQ-P-1.1 LiLiQ-R-1.1 LiLiQ-Rplus-1.1 Libpng Linux-OpenIB Linux-man-pages-1-para "
    "Linux-man-pages-copyleft Linux-man-pages-copyleft-2-para Linux-man-pages-copyleft-var Lucida-Bitmap-Fonts MIPS "
    "MIT MIT-0 MIT-CMU MIT-Click MIT-Festival MIT-Khronos-old MIT-Modern-Variant MIT-STK MIT-Wu MIT-advertising "
    "MIT-enna MIT-feh MIT-kdevelop-ideal MIT-open-group MIT-testregex MITNFA MMIXware MMPL-1.0.1 MPEG-SSG MPL-1.0 "
    "MPL-1.1 MPL-2.0 MPL-2.0-no-copyleft-exception MS-LPL MS-PL MS-RL MTLL MVT-1.1 Mackerras-3-Clause "
    "Mackerras-3-Clause-acknowledgment MakeIndex Martin-Birgmeier McPhee-slideshow Minpack MirOS Motosoto MulanPSL-1.0 "
    "MulanPSL-2.0 Multics Mup NAIST-2003 NASA-1.3 NBPL-1.0 NCBI-PD NCGL-UK-2.0 NCL NCSA NGPL NICTA-1.0 NIST-PD "
    "NIST-PD-TNT NIST-PD-fallback NIST-Software NLOD-1.0 NLOD-2.0 NLPL NOSL NPL-1.0 NPL-1.1 NPOSL-3.0 NRL NTIA-PD NTP "
    "NTP-0 Naumen Net-SNMP NetCDF Newsletr Nokia Noweb Nunit O-UDA-1.0 OAR OCCT-PL OCLC-2.0 ODC-By-1.0 ODbL-1.0 OFFIS "
    "OFL-1.0 OFL-1.0-RFN OFL-1.0-no-RFN OFL-1.1 OFL-1.1-RFN OFL-1.1-no-RFN OGC-1.0 OGDL-Taiwan-1.0 OGL-Canada-2.0 "
    "OGL-UK-1.0 OGL-UK-2.0 OGL-UK-3.0 OGTSL OLDAP-1.1 OLDAP-1.2 OLDAP-1.3 OLDAP-1.4 OLDAP-2.0 OLDAP-2.0.1 OLDAP-2.1 "
    "OLDAP-2.2 OLDAP-2.2.1 OLDAP-2.2.2 OLDAP-2.3 OLDAP-2.4 OLDAP-2.5 OLDAP-2.6 OLDAP-2.7 OLDAP-2.8 OLFL-1.3 OML "
    "OPL-1.0 OPL-UK-3.0 OPUBL-1.0 OSC-1.0 OSET-PL-2.1 OSL-1.0 OSL-1.1 OSL-2.0 OSL-2.1 OSL-3.0 OSSP OpenMDW-1.0 "
    "OpenPBS-2.3 OpenSSL OpenSSL-standalone OpenVision PADL PDDL-1.0 PDL-Japan-1.0 PHP-3.0 PHP-3.01 PPL PSF-2.0 "
    "ParaType-Free-Font-1.3 Parity-6.0.0 Parity-7.0.0 Pixar Plexus PolyForm-Noncommercial-1.0.0 "
    "PolyForm-Small-Business-1.0.0 PostgreSQL Python-2.0 Python-2.0.1 QPL-1.0 QPL-1.0-INRIA-2004 Qhull RHeCos-1.1 "
    "RPL-1.1 RPL-1.5 RPSL-1.0 RSA-MD RSCPL Rdisc Ruby Ruby-pty SAX-PD SAX-PD-2.0 SCEA SGI-B-1.0 SGI-B-1.1 SGI-B-2.0 "
    "SGI-OpenGL SGMLUG-PM SGP4 SHL-0.5 SHL-0.51 SISSL SISSL-1.2 SL SMAIL-GPL SMLNJ SMPPL SNIA SOFA SPL-1.0 SSH-OpenSSH "
    "SSH-short SSLeay-standalone SSPL-1.0 SUL-1.0 SWL Saxpath SchemeReport Sendmail Sendmail-8.23 "
    "Sendmail-Open-Source-1.1 SimPL-2.0 Sleepycat Soundex Spencer-86 Spencer-94 Spencer-99 StandardML-NJ "
    "SugarCRM-1.1.3 Sun-PPP Sun-PPP-2000 SunPro Symlinks TAPR-OHL-1.0 TCL TCP-wrappers TGPPL-1.0 TMate TORQUE-1.1 TOSL "
    "TPDL TPL-1.0 TTWL TTYP0 TU-Berlin-1.0 TU-Berlin-2.0 TekHVC TermReadKey ThirdEye TrustedQSL UCAR UCL-1.0 "
    "UMich-Merit UPL-1.0 URT-RLE Ubuntu-font-1.0 UnRAR Unicode-3.0 Unicode-DFS-2015 Unicode-DFS-2016 Unicode-TOU "
    "UnixCrypt Unlicense Unlicense-libtelnet Unlicense-libwhirlpool VOSTROM VSL-1.0 Vim Vixie-Cron W3C W3C-19980720 "
    "W3C-20150513 WTFNMFPL WTFPL Watcom-1.0 Widget-Workshop WordNet Wsuipa X11 X11-distribute-modifications-variant "
    "X11-no-permit-persons X11-swapped XFree86-1.1 XSkat Xdebug-1.03 Xerox Xfig Xnet YPL-1.0 YPL-1.1 ZPL-1.1 ZPL-2.0 "
    "ZPL-2.1 Zed Zeeff Zend-2.0 Zimbra-1.3 Zimbra-1.4 Zlib any-OSI any-OSI-perl-modules atc-game bcrypt-Solar-Designer "
    "blessing bzip2-1.0.5 bzip2-1.0.6 check-cvs checkmk copyleft-next-0.3.0 copyleft-next-0.3.1 curl cve-tou diffmark "
    "dtoa dvipdfm eCos-2.0 eGenix etalab-2.0 fwlw gSOAP-1.3b generic-xts gnuplot gtkbook hdparm hyphen-bulgarian "
    "iMatix jove libpng-1.6.35 libpng-2.0 libselinux-1.0 libtiff libutil-David-Nugent lsof magaz mailprio man2html "
    "metamail mpi-permissive mpich2 mplus ngrep pkgconf pnmstitch psfrag psutils python-ldap radvd snprintf softSurfer "
    "ssh-keyscan swrule threeparttable ulem w3m wwl wxWindows xinetd xkeyboard-config-Zinoviev xlock xpp xzoom "
    "zlib-acknowledgement"
)
_SPDX_EXCEPTION_TABLE = (
    "389-exception Asterisk-exception Asterisk-linking-protocols-exception Autoconf-exception-2.0 "
    "Autoconf-exception-3.0 Autoconf-exception-generic Autoconf-exception-generic-3.0 Autoconf-exception-macro "
    "Bison-exception-1.24 Bison-exception-2.2 Bootloader-exception CGAL-linking-exception CLISP-exception-2.0 "
    "Classpath-exception-2.0 Classpath-exception-2.0-short DigiRule-FOSS-exception Digia-Qt-LGPL-exception-1.1 "
    "FLTK-exception Fawkes-Runtime-exception Font-exception-2.0 GCC-exception-2.0 GCC-exception-2.0-note "
    "GCC-exception-3.1 GNAT-exception GNOME-examples-exception GNU-compiler-exception GPL-3.0-389-ds-base-exception "
    "GPL-3.0-interface-exception GPL-3.0-linking-exception GPL-3.0-linking-source-exception GPL-CC-1.0 "
    "GStreamer-exception-2005 GStreamer-exception-2008 Gmsh-exception Google-Patent-WebM Independent-modules-exception "
    "KiCad-libraries-exception LGPL-3.0-linking-exception LLGPL LLVM-exception LZMA-exception Libtool-exception "
    "Linux-syscall-note Nokia-Qt-exception-1.1 OCCT-exception-1.0 OCaml-LGPL-linking-exception "
    "OpenJDK-assembly-exception-1.0 PCRE2-exception PS-or-PDF-font-exception-20170817 QPL-1.0-INRIA-2004-exception "
    "Qt-GPL-exception-1.0 Qt-LGPL-exception-1.1 Qwt-exception-1.0 RRDtool-FLOSS-exception-2.0 SANE-exception SHL-2.0 "
    "SHL-2.1 SWI-exception Simple-Library-Usage-exception Spelling-Provider-LGPL-exception Swift-exception "
    "Texinfo-exception UBDL-exception Universal-FOSS-exception-1.0 WxWindows-exception-3.1 "
    "cryptsetup-OpenSSL-exception eCos-exception-2.0 erlang-otp-linking-exception fmt-exception freertos-exception-2.0 "
    "gnu-javamail-exception harbour-exception i2p-gpl-java-exception kvirc-openssl-exception libpri-OpenH323-exception "
    "mif-exception mxml-exception openvpn-openssl-exception polyparse-exception romic-exception "
    "rsync-linking-exception sqlitestudio-OpenSSL-exception stunnel-exception u-boot-exception-2.0 "
    "vsftpd-openssl-exception x11vnc-openssl-exception"
)
_CRATES_IO_CATEGORIES_TABLE = (
    "accessibility aerospace aerospace::drones aerospace::protocols aerospace::simulation aerospace::space-protocols "
    "aerospace::unmanned-aerial-vehicles algorithms api-bindings artificial-intelligence asynchronous authentication "
    "automotive caching command-line-interface command-line-utilities compilers compression computer-vision "
    "concurrency config cryptography cryptography::cryptocurrencies data-structures database database-implementations "
    "date-and-time development-tools development-tools::build-utils development-tools::cargo-plugins "
    "development-tools::debugging development-tools::ffi development-tools::procedural-macro-helpers "
    "development-tools::profiling development-tools::testing email embedded emulators encoding external-ffi-bindings "
    "filesystem finance game-development game-engines games graphics gui hardware-support internationalization "
    "localization mathematics memory-management multimedia multimedia::audio multimedia::encoding multimedia::images "
    "multimedia::video network-programming no-std no-std::no-alloc os os::android-apis os::freebsd-apis os::linux-apis "
    "os::macos-apis os::unix-apis os::windows-apis parser-implementations parsing rendering rendering::data-formats "
    "rendering::engine rendering::graphics-api rust-patterns science science::bioinformatics "
    "science::bioinformatics::genomics science::bioinformatics::proteomics science::bioinformatics::sequence-analysis "
    "science::computational-biology science::computational-biology::structural-modeling "
    "science::computational-biology::systems-biology science::computational-chemistry "
    "science::computational-chemistry::cheminformatics science::computational-chemistry::electronic-structure "
    "science::computational-chemistry::molecular-simulation science::geo science::materials science::neuroscience "
    "science::quantum-computing science::robotics security simulation template-engine text-editors text-processing "
    "value-formatting virtualization visualization wasm web-programming web-programming::http-client "
    "web-programming::http-server web-programming::websocket"
)
SPDX_LICENSE_IDS = frozenset(_SPDX_LICENSE_TABLE.split())
SPDX_EXCEPTION_IDS = frozenset(_SPDX_EXCEPTION_TABLE.split())
CRATES_IO_CATEGORIES = frozenset(_CRATES_IO_CATEGORIES_TABLE.split())
SPDX_LICENSE_REF_PATTERN = re.compile(r"(?:DocumentRef-[A-Za-z0-9.-]+:)?LicenseRef-[A-Za-z0-9.-]+")
SPDX_TOKEN_PATTERN = re.compile(
    r"[ \t]*(?:(\()|(\))|(/)|((?:DocumentRef-[A-Za-z0-9.-]+:)?LicenseRef-[A-Za-z0-9.-]+)|([A-Za-z0-9.+-]+))"
)


def _has_control(text: str) -> bool:
    return any(ord(ch) < 0x20 or ord(ch) == 0x7F for ch in text)


def _valid_ip(kind: type[ipaddress.IPv4Address | ipaddress.IPv6Address], text: str) -> bool:
    try:
        kind(text)
    except ValueError:
        return False
    return True


def is_valid_http_url(url: str) -> bool:
    """Whether `url` is a valid lowercase `http://`/`https://` URL with an IPv4/IPv6 or pure-ASCII non-punycode DNS host.

    Both Python preflight and `idiomatic.arch/crate-publish-metadata` enforce pure-ASCII non-punycode DNS hostnames
    (a strict subset of crates.io / Rust `url` UTS #46 validity) so both gates accept and reject URLs identically.
    """
    if not url or _has_control(url) or any(ch.isspace() for ch in url) or not url.startswith(("http://", "https://")):
        return False
    try:
        parsed = urllib.parse.urlsplit(url)
    except ValueError:
        return False
    netloc = parsed.netloc
    if parsed.scheme not in {"http", "https"} or not netloc or not netloc.isascii() or "@" in netloc:
        return False
    if netloc.startswith("["):
        raw_host, sep, rest = netloc[1:].partition("]")
        if not sep or (rest and (not rest.startswith(":") or STRICT_PORT_PATTERN.fullmatch(rest[1:]) is None)):
            return False
        return "%" not in raw_host and _valid_ip(ipaddress.IPv6Address, raw_host)
    if "[" in netloc or "]" in netloc:
        return False
    raw_host, sep, raw_port = netloc.partition(":")
    if sep and STRICT_PORT_PATTERN.fullmatch(raw_port) is None:
        return False
    if not raw_host:
        return False
    if not raw_host.endswith(".") and _valid_ip(ipaddress.IPv4Address, raw_host):
        return True
    stripped = raw_host.removesuffix(".")
    if not stripped or len(stripped) > 253:
        return False
    labels = stripped.split(".")
    if NUMERIC_OR_HEX_LABEL.fullmatch(labels[-1]):
        return False
    return all(
        HOST_LABEL_PATTERN.fullmatch(label) is not None and not label.lower().startswith("xn--") for label in labels
    )


def _tokenize_spdx(expression: str) -> list[str] | None:
    if "\n" in expression or "\r" in expression:
        return None
    tokens: list[str] = []
    pos, length = 0, len(expression)
    while pos < length:
        if expression[pos] in {" ", "\t"}:
            pos += 1
            continue
        match = SPDX_TOKEN_PATTERN.match(expression, pos)
        token = None if match is None else next((g for g in match.groups() if g is not None), None)
        if match is None or token is None:
            return None
        tokens.append(token)
        pos = match.end()
    return tokens


def is_valid_spdx_expression(expression: str) -> bool:
    """Validate an SPDX expression matching crates.io (`AND`/`and`/`OR`/`or`/`WITH`/`with` plus legacy `/`)."""
    tokens = _tokenize_spdx(expression)
    if not tokens:
        return False
    idx = 0

    def parse_chain(ops: set[str], sub: typing.Callable[[], bool]) -> bool:
        nonlocal idx
        if not sub():
            return False
        while idx < len(tokens) and tokens[idx] in ops:
            idx += 1
            if not sub():
                return False
        return True

    def parse_primary() -> bool:
        nonlocal idx
        if idx >= len(tokens):
            return False
        tok = tokens[idx]
        if tok == "(":
            idx += 1
            if not parse_expr() or idx >= len(tokens) or tokens[idx] != ")":
                return False
            idx += 1
            return True
        if tok in {")", "/", "AND", "and", "OR", "or", "WITH", "with"}:
            return False
        if (
            SPDX_LICENSE_REF_PATTERN.fullmatch(tok)
            or tok in SPDX_LICENSE_IDS
            or (
                tok.endswith("+")
                and not (base := tok.removesuffix("+")).endswith(("-only", "-or-later"))
                and base in SPDX_LICENSE_IDS
            )
        ):
            idx += 1
        else:
            return False
        if idx < len(tokens) and tokens[idx] in {"WITH", "with"}:
            idx += 1
            if idx >= len(tokens) or tokens[idx] not in SPDX_EXCEPTION_IDS:
                return False
            idx += 1
        return True

    def parse_expr() -> bool:
        return parse_chain({"OR", "or", "/"}, lambda: parse_chain({"AND", "and"}, parse_primary))

    return parse_expr() and idx == len(tokens)


def is_wildcard_version_req(req: str) -> bool:
    """Whether `req` is empty or contains an unrestricted Rust semver wildcard (`*`, `x`, `X`, `= *`, `^x`, etc.)."""
    stripped = req.strip()
    if not stripped:
        return True
    return any(
        not part or UNRESTRICTED_WILDCARD_PART.fullmatch(part) is not None
        for part in (segment.strip() for segment in stripped.split(","))
    )


def is_stripped_dev_dep(dep: dict) -> bool:
    """Whether Cargo strips `dep` during packaging (unversioned `path` or `git` dev-dependency)."""
    if dep.get("kind") != "dev":
        return False
    req = dep.get("req")
    if not isinstance(req, str) or not is_wildcard_version_req(req):
        return False
    source = dep.get("source")
    return dep.get("path") is not None or (isinstance(source, str) and source.startswith("git+"))


def manifest_badges(package: dict) -> dict:
    """Read `[badges]` from the crate's manifest on disk, failing loudly if the manifest is missing."""
    if badges := package.get("badges"):
        return badges
    manifest = Path(package["manifest_path"])
    if not manifest.is_file():
        raise RuntimeError(f"{package['name']}: manifest missing at {manifest}")
    doc = tomllib.loads(manifest.read_text(encoding="utf-8"))
    raw = doc.get("badges")
    if raw is None:
        return {}
    if not isinstance(raw, dict):
        raise TypeError(f"{package['name']}: [badges] in {manifest} must be a table")
    return raw


def _serialize_dep(dep: dict) -> dict:
    entry = {
        "name": dep["name"],
        "version_req": dep.get("req", ""),
        "features": dep.get("features", []),
        "optional": dep.get("optional", False),
        "default_features": dep.get("uses_default_features", True),
        "target": dep.get("target"),
        "kind": dep.get("kind") or "normal",
    }
    if dep.get("registry") is not None:
        entry["registry"] = dep["registry"]
    if dep.get("rename") is not None:
        entry["explicit_name_in_toml"] = dep["rename"]
    return entry


def estimate_upload_metadata_bytes(package: dict, readme_text: str | None) -> int:
    """Exact UTF-8 byte length of Cargo's crates.io upload JSON payload (omitting None optional dep fields)."""
    pub_deps = [d for d in package.get("dependencies") or () if not is_stripped_dev_dep(d)]
    payload: dict[str, object] = {
        "name": package["name"],
        "vers": package["version"],
        "deps": [_serialize_dep(d) for d in pub_deps],
        "features": package.get("features") or {},
        "authors": package.get("authors") or [],
        "readme": readme_text,
        "readme_file": package.get("readme"),
        "keywords": package.get("keywords") or [],
        "categories": package.get("categories") or [],
        "badges": manifest_badges(package),
    }
    for key in (
        "description",
        "documentation",
        "homepage",
        "license",
        "license_file",
        "repository",
        "links",
        "rust_version",
    ):
        payload[key] = package.get(key)
    return len(json.dumps(payload, ensure_ascii=False, separators=(",", ":")).encode("utf-8"))


def validate_publish_metadata(package: dict) -> list[str]:
    """Validate crates.io server-side manifest rules and repository release policy on one `cargo metadata` entry."""
    name, problems, pkg_dir = package["name"], [], Path(package["manifest_path"]).parent
    if len(str(package.get("version", ""))) > MAX_VERSION_CHARS:
        problems.append(f"{name}: version exceeds crates.io {MAX_VERSION_CHARS}-character limit")
    keywords = package.get("keywords") or []
    if len(keywords) > MAX_KEYWORDS:
        problems.append(f"{name}: declares {len(keywords)} keywords (crates.io limit is {MAX_KEYWORDS})")
    for kw in keywords:
        if not isinstance(kw, str) or KEYWORD_PATTERN.fullmatch(kw) is None:
            problems.append(f"{name}: invalid crates.io keyword {kw!r}")
    categories = package.get("categories") or []
    if len(categories) > MAX_CATEGORIES:
        problems.append(f"{name}: declares {len(categories)} categories (crates.io limit is {MAX_CATEGORIES})")
    for cat in categories:
        if not isinstance(cat, str) or cat not in CRATES_IO_CATEGORIES:
            problems.append(f"{name}: unknown crates.io category slug {cat!r}")
    features = package.get("features") or {}
    if len(features) > MAX_FEATURES:
        problems.append(f"{name}: declares {len(features)} features (crates.io limit is {MAX_FEATURES})")
    for fn, fv in features.items():
        if isinstance(fv, list) and len(fv) > MAX_FEATURES:
            problems.append(f"{name}: feature {fn!r} enables {len(fv)} entries (limit is {MAX_FEATURES})")
    pub_deps = [d for d in package.get("dependencies") or () if not is_stripped_dev_dep(d)]
    if len(pub_deps) > MAX_DEPENDENCIES:
        problems.append(f"{name}: declares {len(pub_deps)} publishable dependencies (limit is {MAX_DEPENDENCIES})")
    for dep in pub_deps:
        if isinstance(dep.get("req"), str) and is_wildcard_version_req(dep["req"]):
            problems.append(
                f"{name}: dependency {dep['name']!r} uses forbidden wildcard version requirement {dep['req']!r}"
            )
        alias = dep.get("rename")
        if alias is not None and (not isinstance(alias, str) or ALIAS_PATTERN.fullmatch(alias) is None):
            problems.append(f"{name}: dependency {dep['name']!r} has invalid alias {alias!r}")
    desc = package.get("description")
    if not isinstance(desc, str) or not desc.strip():
        problems.append(f"{name}: missing non-empty crates.io description")
    else:
        if "\x00" in desc:
            problems.append(f"{name}: description contains a forbidden NUL byte")
        if (desc_bytes := len(desc.encode("utf-8"))) > MAX_DESCRIPTION_BYTES:
            problems.append(f"{name}: description is {desc_bytes} UTF-8 bytes (limit is {MAX_DESCRIPTION_BYTES})")
    if isinstance(links := package.get("links"), str) and _has_control(links):
        problems.append(f"{name}: links contains a forbidden control or NUL byte")
    lic, lic_file = package.get("license"), package.get("license_file")
    if lic is not None and (not isinstance(lic, str) or not is_valid_spdx_expression(lic)):
        problems.append(f"{name}: invalid SPDX license expression {lic!r}")
    if lic_file is not None and (not isinstance(lic_file, str) or not lic_file.strip()):
        problems.append(f"{name}: empty license-file path")
    elif isinstance(lic_file, str) and not (pkg_dir / lic_file).is_file():
        problems.append(f"{name}: license-file {lic_file!r} does not exist at {pkg_dir / lic_file}")
    elif lic is None and lic_file is None:
        problems.append(f"{name}: missing license or license-file required by crates.io")
    repo = package.get("repository")
    if not isinstance(repo, str) or not repo.strip():
        problems.append(f"{name}: missing repository (required by repository release policy)")
    elif not is_valid_http_url(repo):
        problems.append(f"{name}: invalid repository URL {repo!r}")
    for opt in ("homepage", "documentation"):
        if (val := package.get(opt)) is not None and (not isinstance(val, str) or not is_valid_http_url(val)):
            problems.append(f"{name}: invalid {opt} URL {val!r}")
    readme_text: str | None = None
    if isinstance(readme := package.get("readme"), str) and readme.strip():
        if not (readme_path := pkg_dir / readme).is_file():
            problems.append(f"{name}: readme {readme!r} does not exist at {readme_path}")
        else:
            try:
                readme_text = readme_path.read_bytes().decode("utf-8")
            except UnicodeDecodeError:
                problems.append(f"{name}: readme {readme!r} is not valid UTF-8")
            else:
                if "\x00" in readme_text:
                    problems.append(f"{name}: readme {readme!r} contains a forbidden NUL byte")
    if (upload_bytes := estimate_upload_metadata_bytes(package, readme_text)) > MAX_UPLOAD_METADATA_BYTES:
        problems.append(f"{name}: serialized crates.io upload metadata is {upload_bytes} bytes")
    return problems


def tarball_path(metadata: dict, package: dict) -> Path:
    if not (target_directory := metadata.get("target_directory")):
        raise RuntimeError(f"{package['name']}: cargo metadata omitted target_directory")
    # Cargo stages `cargo publish` tarballs under `target/package/tmp-crate/` (distinct from `cargo package`).
    return Path(target_directory) / "package" / "tmp-crate" / f"{package['name']}-{package['version']}.crate"


def _stream_decompressed_size(archive: Path, limit: int) -> int:
    total = 0
    with gzip.open(archive, mode="rb") as stream:
        while chunk := stream.read(65_536):
            total += len(chunk)
            if total > limit:
                return total
    return total


def _parse_packaged_cargo_toml(bundle: tarfile.TarFile, member: tarfile.TarInfo, tag: str) -> dict:
    if (extracted := bundle.extractfile(member)) is None:
        raise RuntimeError(f"{tag}: packaged Cargo.toml cannot be read")
    try:
        return tomllib.loads(extracted.read().decode("utf-8"))
    except (UnicodeDecodeError, tomllib.TOMLDecodeError) as error:
        raise RuntimeError(f"{tag}: packaged Cargo.toml is malformed: {error}") from error


def _validate_tarball_path(member: tarfile.TarInfo, prefix: str, tag: str) -> tuple[str, list[str]]:
    if not (member.isreg() or member.isdir()):
        raise RuntimeError(f"{tag}: packaged tarball contains forbidden entry {member.name!r}")
    raw = member.name.rstrip("/")
    if not raw or raw.startswith("/"):
        raise RuntimeError(f"{tag}: packaged tarball contains unsafe path {member.name!r}")
    parts = raw.split("/")
    if any(p in {"", ".", ".."} for p in parts):
        raise RuntimeError(f"{tag}: packaged tarball contains noncanonical path {member.name!r}")
    if any(any(c in FORBIDDEN_PATH_CHARS or ord(c) < 32 or ord(c) == 0x7F for c in seg) for seg in parts):
        raise RuntimeError(f"{tag}: packaged tarball contains forbidden filename characters in {member.name!r}")
    if raw == prefix and not member.isdir():
        raise RuntimeError(f"{tag}: regular file cannot have root prefix name {member.name!r}")
    if raw != prefix and not raw.startswith(f"{prefix}/"):
        raise RuntimeError(f"{tag}: tarball entry {member.name!r} outside {prefix}/")
    if len(raw.encode("utf-8")) > MAX_CRATE_PATH_BYTES or any(
        len(seg.encode("utf-8")) > MAX_CRATE_PATH_SEGMENT_BYTES for seg in parts
    ):
        raise RuntimeError(f"{tag}: tarball path exceeds length limits: {member.name!r}")
    return raw, parts


def _validate_packaged_manifest(packaged_doc: dict, package: dict, tag: str) -> None:
    """Authoritative check on Cargo's packaged `Cargo.toml` inside `.crate`."""
    pkg = packaged_doc.get("package")
    if not isinstance(pkg, dict) or pkg.get("name") != package["name"] or pkg.get("version") != package["version"]:
        raise RuntimeError(f"{tag}: packaged Cargo.toml [package] name/version does not match {tag}")
    sections = ("dependencies", "dev-dependencies", "build-dependencies")
    dep_tables = [packaged_doc.get(k) for k in sections]
    if isinstance(targets := packaged_doc.get("target"), dict):
        dep_tables += [t.get(k) for t in targets.values() if isinstance(t, dict) for k in sections]
    for table in (t for t in dep_tables if isinstance(t, dict)):
        for dep_key, spec in table.items():
            if ALIAS_PATTERN.fullmatch(dep_key) is None:
                raise RuntimeError(f"{tag}: packaged Cargo.toml has invalid dependency key {dep_key!r}")
            req = spec if isinstance(spec, str) else spec.get("version") if isinstance(spec, dict) else None
            if not isinstance(req, str) or is_wildcard_version_req(req):
                raise RuntimeError(f"{tag}: packaged Cargo.toml dependency {dep_key!r} has missing or wildcard version")


def verify_tarball(metadata: dict, package: dict) -> int:
    """Verify `.crate` compressed size, full gzip-decompressed size, entry hygiene, and packaged manifest/README limits."""
    tag, archive = f"{package['name']} {package['version']}", tarball_path(metadata, package)
    if not archive.is_file():
        raise RuntimeError(f"{tag}: packaged tarball missing at {archive}")
    if (size := archive.stat().st_size) > MAX_CRATE_TARBALL_BYTES:
        raise RuntimeError(f"{tag}: tarball {archive.name} is {size} bytes (exceeds {MAX_CRATE_TARBALL_BYTES})")
    if (unpacked := _stream_decompressed_size(archive, MAX_CRATE_UNPACKED_BYTES)) > MAX_CRATE_UNPACKED_BYTES:
        raise RuntimeError(
            f"{tag}: decompressed tarball stream is {unpacked} bytes (exceeds {MAX_CRATE_UNPACKED_BYTES})"
        )
    prefix = f"{package['name']}-{package['version']}"
    cargo_toml_path = f"{prefix}/Cargo.toml"
    special_files = {cargo_toml_path, f"{prefix}/.cargo_vcs_info.json"}
    seen_lower, file_lower, dir_lower, sizes_by_path, packaged_doc = set(), set(), set(), {}, None
    with tarfile.open(archive, mode="r:gz") as bundle:
        for entry_count, member in enumerate(bundle.getmembers(), start=1):
            if entry_count > MAX_CRATE_ENTRIES:
                raise RuntimeError(f"{tag}: packaged tarball exceeds {MAX_CRATE_ENTRIES} entries")
            raw, parts = _validate_tarball_path(member, prefix, tag)
            lowered = raw.lower()
            if lowered in seen_lower:
                raise RuntimeError(f"{tag}: packaged tarball contains duplicate path {raw!r}")
            seen_lower.add(lowered)
            for depth in range(1, len(parts)):
                ancestor = "/".join(parts[:depth]).lower()
                if ancestor in file_lower:
                    raise RuntimeError(f"{tag}: tarball path conflict between file and directory at {raw!r}")
                dir_lower.add(ancestor)
            if (member.isdir() and lowered in file_lower) or (not member.isdir() and lowered in dir_lower):
                raise RuntimeError(f"{tag}: tarball path conflict between file and directory at {raw!r}")
            (dir_lower if member.isdir() else file_lower).add(lowered)
            if member.isreg():
                sizes_by_path[raw] = member.size
                if raw == cargo_toml_path:
                    if member.size > MAX_UPLOAD_METADATA_BYTES:
                        raise RuntimeError(f"{tag}: {cargo_toml_path} exceeds {MAX_UPLOAD_METADATA_BYTES} bytes")
                    packaged_doc = _parse_packaged_cargo_toml(bundle, member, tag)
    if packaged_doc is None:
        raise RuntimeError(f"{tag}: packaged tarball missing required {cargo_toml_path}")
    _validate_packaged_manifest(packaged_doc, package, tag)
    if isinstance(packaged_readme := packaged_doc["package"].get("readme"), str) and packaged_readme.strip():
        norm_readme = posixpath.normpath(packaged_readme)
        if norm_readme.startswith(("..", "/")):
            raise RuntimeError(f"{tag}: packaged Cargo.toml declares invalid readme path {packaged_readme!r}")
        readme_entry = f"{prefix}/{norm_readme}"
        if readme_entry not in sizes_by_path:
            raise RuntimeError(f"{tag}: packaged tarball missing declared readme {readme_entry!r}")
        special_files.add(readme_entry)
    for special in special_files:
        if (file_size := sizes_by_path.get(special)) is not None and file_size > MAX_UPLOAD_METADATA_BYTES:
            raise RuntimeError(f"{tag}: {special} is {file_size} bytes (exceeds {MAX_UPLOAD_METADATA_BYTES})")
    return size
