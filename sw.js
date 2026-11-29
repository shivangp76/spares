// Lets the app open without a network connection. Built into `dist/sw.js` by the `service-worker`
// plugin in vite.config.ts, which fills in the build hash and the files to precache and keep.
//
// Only the app itself is cached here. Data from the server (`/api`, `/files`) is kept only by a
// device that keeps a copy of the collection, in caches of its own (see src/local/copy.ts).

const BUILD = "4cba5c689bd217cb";
// Hashed scripts, styles, and fonts (`assets/*`), kept across builds until dropped
const PRECACHE = [
  "assets/ActionResult-CIMeAaUt.js",
  "assets/AuthLayout-Cjuv8cri.js",
  "assets/CardsPage-DHT0EU1B.js",
  "assets/ConflictsPage-CGI8nC7m.js",
  "assets/GraphPage-BNMdmANw.js",
  "assets/HelpDialog-DeVtiWxb.js",
  "assets/HistoryPage-BvJuRWe4.js",
  "assets/Icons-LWNe8wFN.js",
  "assets/ImageOcclusionEditor-BWXU7rUW.js",
  "assets/ImageOcclusionPage-DVxZemC3.js",
  "assets/KeywordsPage-7gEtHxFR.js",
  "assets/LinkRelationMark--0U7OmSi.js",
  "assets/LoginPage-CRa-D-Ty.js",
  "assets/LookupLayer-Busn13Sw.js",
  "assets/ManualPage-BUuPdNCR.js",
  "assets/Navbar-89s50n-F.js",
  "assets/NewNoteForm-CjonoV9E.js",
  "assets/NewNoteForm-CxNWwa75.js",
  "assets/NoteDetail-BR9UHXYE.js",
  "assets/NoteDetail-Bu24F9Y6.js",
  "assets/NoteSyntaxHelp-JVR7bwjJ.js",
  "assets/NotesPage-CMXL--OS.js",
  "assets/OptimizeNudge-Bl2ZUE9U.js",
  "assets/PageTitle-UUew_3P_.js",
  "assets/Pagination-LBYguFSu.js",
  "assets/ParsersPage-DHfiT4dP.js",
  "assets/QueuePositions-RWcjmKys.js",
  "assets/ResetPasswordPage-ZVsiWkM_.js",
  "assets/ReviewPage-DCgjQrRp.js",
  "assets/SavedSearches-CZE-qi6e.js",
  "assets/SearchInput-D-KDavCz.js",
  "assets/SettingsPage-BxzXTpVY.js",
  "assets/SignupPage-Cz7qREal.js",
  "assets/Skeleton-B8Xh4cFH.js",
  "assets/StatisticsPage-CCDSOKo2.js",
  "assets/TagsPage-COYiDa8W.js",
  "assets/VimAnswerInput-BONKwTDJ.js",
  "assets/_rolldown_dynamic_import_helper-CIAwlR2T.js",
  "assets/apl-gfMMiTNf.js",
  "assets/asciiarmor-C_eisQCp.js",
  "assets/ask--4ToOaRB.js",
  "assets/asn1-DCl_8MCW.js",
  "assets/asterisk-BEn0Cwpx.js",
  "assets/brainfuck-D5EjA2JK.js",
  "assets/browser-z46rjwMn.js",
  "assets/chunk-OB3PAWPO-CRnEHpO5.js",
  "assets/client-CoU6XK-7.js",
  "assets/clike-xvONpD0Z.js",
  "assets/clojure-BflJGmDX.js",
  "assets/cmake-84nbDH0I.js",
  "assets/cobol-DHLQUbN7.js",
  "assets/coffeescript-De_zI4J0.js",
  "assets/collectionSettings-9VOnXG3S.js",
  "assets/commonlisp-DgAKBe0r.js",
  "assets/compiler-BaGG8iut.js",
  "assets/compiler-Cva1u52_.js",
  "assets/compiler-aydB40-K.js",
  "assets/components-Bmct26Rg.js",
  "assets/components-CyO0Szs7.js",
  "assets/config-BHZzHGez.js",
  "assets/config-hp-hil0N.js",
  "assets/copy-BkWMZPVd.js",
  "assets/crystal-Bl6YKCG_.js",
  "assets/css-CnaYoQib.js",
  "assets/cypher-p9eYesGn.js",
  "assets/d-DWkQyNnU.js",
  "assets/dataVersion-DNyYa4RW.js",
  "assets/demo-BsA6aDSv.js",
  "assets/dialogs-COG3gmF0.js",
  "assets/dialogs-DdoAUb8E.js",
  "assets/diff-ChtP43wD.js",
  "assets/dist-3F17aJQy.js",
  "assets/dist-4yYdIzMk.js",
  "assets/dist-B32lKHc8.js",
  "assets/dist-B4DT5ThU.js",
  "assets/dist-BBW-2EhL.js",
  "assets/dist-BGnFpmup.js",
  "assets/dist-BP7lMpkl.js",
  "assets/dist-BaE-CvTa.js",
  "assets/dist-Bewr_eEk.js",
  "assets/dist-Bk5UUDW2.js",
  "assets/dist-BtDpuIU9.js",
  "assets/dist-BtK5hJsV.js",
  "assets/dist-BzETXwXd.js",
  "assets/dist-C-HrqYjk.js",
  "assets/dist-C4RPt0fe.js",
  "assets/dist-CGptCj1q.js",
  "assets/dist-CSbOIeDm.js",
  "assets/dist-C_ODgOvy.js",
  "assets/dist-Ca9nNo0D.js",
  "assets/dist-CmM8Q2VW.js",
  "assets/dist-CpGYVLPd.js",
  "assets/dist-CqD82A4B.js",
  "assets/dist-D3fqeZnG.js",
  "assets/dist-D7qUxBxk.js",
  "assets/dist-DuATJmOl.js",
  "assets/dist-DvRh3fXA.js",
  "assets/dist-L9meuTrA.js",
  "assets/dist-LdIuoO_1.js",
  "assets/dist-u4cmP4T1.js",
  "assets/dist-yfw1gg7h.js",
  "assets/dockerfile-DJkHQgkl.js",
  "assets/dtd-DTF72YNO.js",
  "assets/dylan-S7ucR4pR.js",
  "assets/ebnf-D4c0_ac3.js",
  "assets/ecl-BVIeWmwY.js",
  "assets/eiffel-BEjRio4Q.js",
  "assets/elm-Cshzl8qu.js",
  "assets/en-BPSLNRJl.js",
  "assets/en-BxZGIEt2.js",
  "assets/en-CQobuBlT.js",
  "assets/en-CSFY_H4c.js",
  "assets/en-DWfVL-us.js",
  "assets/en-DklMK9L9.js",
  "assets/en-Mk96lCT-.js",
  "assets/en-_wYrtxcZ.js",
  "assets/en-jpuDFrnV.js",
  "assets/en-qz4ReOI4.js",
  "assets/erlang-BV0c4Hdn.js",
  "assets/ext-connector-ByyclZpW.js",
  "assets/ext-eyedropper-NG4sv_Mm.js",
  "assets/ext-grid-Dy6TxaZg.js",
  "assets/ext-helloworld-BUNWDvp3.js",
  "assets/ext-layer_view-Bn3HPDTC.js",
  "assets/ext-markers-Dhmw3N6c.js",
  "assets/ext-opensave-D-o2QNJM.js",
  "assets/ext-overview_window-D5eMnpqJ.js",
  "assets/ext-panning-P5att6C4.js",
  "assets/ext-polystar-Cs5aAhvZ.js",
  "assets/ext-shapes-DOYMwelT.js",
  "assets/ext-spares-DvlhhuhZ.js",
  "assets/ext-storage-V7NTSZtF.js",
  "assets/factor-LKH5gN8L.js",
  "assets/fcl-ClOhbFR7.js",
  "assets/forth-D6RzAl64.js",
  "assets/fortran-Bt6PBEDR.js",
  "assets/fr-BGAp9lCq.js",
  "assets/fr-Bqzu3iIC.js",
  "assets/fr-CAgXzjou.js",
  "assets/fr-CzA673lU.js",
  "assets/fr-DCZrAp59.js",
  "assets/fr-WwqJHETm.js",
  "assets/fr-dvJtPGzl.js",
  "assets/gas-BHEdbvp9.js",
  "assets/gherkin-oBAE_ms0.js",
  "assets/global-compiler-xgsxOSVm.js",
  "assets/global-renderer-BL2iatjc.js",
  "assets/graphLayout.worker-4gtzzgsr.js",
  "assets/groovy-CUrWKPia.js",
  "assets/haskell-BRsoo5mP.js",
  "assets/haxe-DjVOVvNP.js",
  "assets/http-CLVgA2GD.js",
  "assets/idl-BUZw3wgd.js",
  "assets/index.modern-Bu0PkAH9.js",
  "assets/javascript-DZ4Qsoqy.js",
  "assets/javascript-lj9EKOz0.js",
  "assets/jsx-runtime-BOy446NO.js",
  "assets/julia-CQfgDRfP.js",
  "assets/lang.af-DtyHx7Xd.js",
  "assets/lang.ar-DRkaNfGw.js",
  "assets/lang.az-B2lOsvIc.js",
  "assets/lang.be-CiP2jN6V.js",
  "assets/lang.bg-3v8bP0zl.js",
  "assets/lang.ca-XrqQDSi7.js",
  "assets/lang.cs-B8MlAYYN.js",
  "assets/lang.cy-DLlU6dcj.js",
  "assets/lang.da-DXs4upPS.js",
  "assets/lang.de-CvOgGD6L.js",
  "assets/lang.el-DgM7VAJO.js",
  "assets/lang.en-C1eKJAAl.js",
  "assets/lang.es-zQHU-qmG.js",
  "assets/lang.et-Bsg9a6nY.js",
  "assets/lang.fa-Bx96Z6nK.js",
  "assets/lang.fi-CP3cHuTM.js",
  "assets/lang.fr-axIGEWFc.js",
  "assets/lang.fy-DP8RH1Pz.js",
  "assets/lang.ga-BaBxUuGK.js",
  "assets/lang.gl-CsiMIWg7.js",
  "assets/lang.he-CdEa9UJ0.js",
  "assets/lang.hi-2epGyqnp.js",
  "assets/lang.hr-DkIueaDW.js",
  "assets/lang.hu-jet0IyJx.js",
  "assets/lang.hy-CjskxrxJ.js",
  "assets/lang.id-DRSpYE1T.js",
  "assets/lang.is-CG3VdAbo.js",
  "assets/lang.it-BOU_LhIU.js",
  "assets/lang.ja-DX1S8G76.js",
  "assets/lang.ko-bvLedyx7.js",
  "assets/lang.lt-C2726ro4.js",
  "assets/lang.lv-Dfmbx_D4.js",
  "assets/lang.mk-D7GxRBCd.js",
  "assets/lang.ms-DoZDVqyr.js",
  "assets/lang.mt-MCQUTrYP.js",
  "assets/lang.nl-eS66J10m.js",
  "assets/lang.no-Buy3gujD.js",
  "assets/lang.pl-DlHUZPvc.js",
  "assets/lang.pt-BR-Ot_3UJRg.js",
  "assets/lang.pt-PT-Bne9XEOm.js",
  "assets/lang.ro-BqwhihRd.js",
  "assets/lang.ru-BjJHEfxV.js",
  "assets/lang.sk-BWU-dr80.js",
  "assets/lang.sl-D2JTsjWL.js",
  "assets/lang.sq-CNEXwNnA.js",
  "assets/lang.sr-C6R3lb2F.js",
  "assets/lang.sv-BV3xCzpY.js",
  "assets/lang.sw-CW6XIEOc.js",
  "assets/lang.test-Dgu_Jvxw.js",
  "assets/lang.th-C6mlR51E.js",
  "assets/lang.tl-CmNIUP40.js",
  "assets/lang.tr-xd4ZfZr2.js",
  "assets/lang.uk-DaV9gO1W.js",
  "assets/lang.vi-CefSbsFl.js",
  "assets/lang.yi-Dl9jsdxQ.js",
  "assets/lang.zh-CN-Ef_0q-cZ.js",
  "assets/lang.zh-HK-jid2ZsLE.js",
  "assets/lang.zh-TW-CGcgMxHF.js",
  "assets/lezer-CIFFT8cz.js",
  "assets/livescript-BXxG0Yva.js",
  "assets/logo-DEImQrIy.svg",
  "assets/lua-DPCEkfD_.js",
  "assets/main-DoGRIgRp.css",
  "assets/main-c7aMlwK0.js",
  "assets/marked.esm-DbRKK65a.js",
  "assets/mathematica-u8YMmbU0.js",
  "assets/mbox-BEMVcqjs.js",
  "assets/mirc-C9zpzAZU.js",
  "assets/mllike-B45xgp2S.js",
  "assets/modelica-CqHI_q-D.js",
  "assets/modulepreload-polyfill-P2Xu9kJm.js",
  "assets/mscgen-qgSLujhx.js",
  "assets/mumps-BSzj6Xyz.js",
  "assets/nginx-C-ORUuei.js",
  "assets/notesBefore-CxPjgKGG.js",
  "assets/nsis-viPvXFiq.js",
  "assets/ntriples-CzMBulkp.js",
  "assets/octave-D2Q8cUp1.js",
  "assets/oz-BwTct_5T.js",
  "assets/pages-Bb6lDIcj.js",
  "assets/pandoc.worker-BvEYrbFG.js",
  "assets/pascal-Dp_KdFgX.js",
  "assets/perl-BkSkiI9m.js",
  "assets/pig-AF4Hwhju.js",
  "assets/powershell-D8WpQPaX.js",
  "assets/preload-helper-DRUhR131.js",
  "assets/properties-C357ku5U.js",
  "assets/protobuf-D1ij_kNL.js",
  "assets/pug-CGoiHVBP.js",
  "assets/puppet-BZyAS7I4.js",
  "assets/python-B_1Jd8HM.js",
  "assets/q-B9NhS7L_.js",
  "assets/quickCapture-BbNaoOYw.js",
  "assets/r-CxDmU1I4.js",
  "assets/react-DvXU6kJ2.js",
  "assets/renderer-B1ZVx9BT.js",
  "assets/rpm-gpDK5sbt.js",
  "assets/ruby-ChfNwlCY.js",
  "assets/sas-C2OyD2Y6.js",
  "assets/scheme-D9qYN0V5.js",
  "assets/searchCompletion-D_XI0vK6.js",
  "assets/shell-DwuoZtxw.js",
  "assets/shortcuts-C4lEhP9K.js",
  "assets/shortcuts-DAMbU2_7.js",
  "assets/sieve-tLWDfEkZ.js",
  "assets/simple-mode-DXiLM1-G.js",
  "assets/smalltalk-BLp5-jwC.js",
  "assets/solr-B78wSQJQ.js",
  "assets/sparql-Dz-mlCAC.js",
  "assets/spreadsheet-CTIncYxj.js",
  "assets/sql-DuQMFDvy.js",
  "assets/stex-D-SddQWX.js",
  "assets/storageDialog-BhrREORT.js",
  "assets/storageDialog-DxGnWJke.js",
  "assets/stylus-BOVgKnng.js",
  "assets/sv-BBoXL1zk.js",
  "assets/sv-BiQHTAG-.js",
  "assets/sv-Bnmi3-e1.js",
  "assets/sv-CEsQm7Y0.js",
  "assets/sv-XoSCIBXu.js",
  "assets/sv-tO7HXZUJ.js",
  "assets/svgcanvas-DNwYa02L.js",
  "assets/svgedit-BnqgKMhX.js",
  "assets/svgedit-DAE3fnas.css",
  "assets/swift-DKB6_1j6.js",
  "assets/tcl-BGfruO1u.js",
  "assets/texgyreheros-bold-BPARiUcX.otf",
  "assets/texgyreheros-bolditalic-C2CqWbJU.otf",
  "assets/texgyreheros-italic-BANemmU7.otf",
  "assets/texgyreheros-regular-DiJ_URx-.otf",
  "assets/textile-C4jVoHG1.js",
  "assets/theme-ShpqJGG0.js",
  "assets/tiddlywiki-VlUiK86J.js",
  "assets/tiki-CvUEFusT.js",
  "assets/toml-BPTmHmyx.js",
  "assets/tr-B-_s2GHe.js",
  "assets/tr-C4YFXhut.js",
  "assets/tr-CLuGFaEv.js",
  "assets/tr-CxTSbJHp.js",
  "assets/tr-DG7gwWQx.js",
  "assets/tr-T-SqUTZo.js",
  "assets/tr-gFkMKeru.js",
  "assets/troff-C2dAgh7P.js",
  "assets/ttcn-PPSTk1ow.js",
  "assets/ttcn-cfg-2b4Gb5sE.js",
  "assets/turtle-Cx3rYX2g.js",
  "assets/uk-4Z95-sGl.js",
  "assets/uk-Ce003Lou.js",
  "assets/uk-CzGNMpIq.js",
  "assets/uk-DDOlnIvc.js",
  "assets/uk-DY8Mr80Z.js",
  "assets/uk-SD1w70wx.js",
  "assets/uk-W33cWGZk.js",
  "assets/useAuth-B2Qny2MO.js",
  "assets/useCardStates-BsYdBhTj.js",
  "assets/useClientPages-C9A-wy3m.js",
  "assets/useDetailView-BMUUSC_k.js",
  "assets/useListKeys-CroeTw7t.js",
  "assets/useMediaQuery-DXo4CQyi.js",
  "assets/usePageKeys-DVusFCep.js",
  "assets/useRecentSearches-D5ZDuNU6.js",
  "assets/useRowKeys-oImzrZGG.js",
  "assets/useSavedSearches-6FWppgeB.js",
  "assets/useTableWidths-ByfVrE_e.js",
  "assets/utils-BCYcKfVu.js",
  "assets/vb-BthdM_4N.js",
  "assets/vbscript-D9f6rSsU.js",
  "assets/velocity-CqftRsjg.js",
  "assets/verilog-CjI9Y6RI.js",
  "assets/vhdl-kS471soi.js",
  "assets/vimCommands-BMRrk-30.js",
  "assets/wasm-CHU_kDjo.js",
  "assets/wasm-pack-shim-D2rF4aPu.js",
  "assets/wasm-pack-shim-DO0jutvd.js",
  "assets/webidl-D5jiJvOU.js",
  "assets/worker-Cgix7dWL.js",
  "assets/xquery-BKJx4mf9.js",
  "assets/yacas-CXXgtw0p.js",
  "assets/z80-Co3PbHdE.js",
  "assets/zh-CN-C7178Lr5.js",
  "assets/zh-CN-D414AxiW.js",
  "assets/zh-CN-DSi7xQ6l.js",
  "assets/zh-CN-DrtfLRX5.js",
  "assets/zh-CN-JDqbfWSn.js",
  "assets/zh-CN-PMAafEMw.js",
  "assets/zh-CN-VHZHlfcx.js",
  "assets/zh-CN-_beFv-PZ.js",
  "assets/zh-CN-scP_AoUe.js"
];
// Unhashed root files (`index.html`, `manifest.webmanifest`, icons, `build.json`), replaced on
// every build inside `PAGE_CACHE`
const PAGE_FILES = [
  "apple-touch-icon.png",
  "build.json",
  "icon-192.png",
  "icon-512.png",
  "icon.svg",
  "index.html",
  "manifest.webmanifest"
];
// Files of this build cached when first loaded, e.g. the Typst compiler, which are kept across
// builds that have them since their names are hashed
const KEEP = [
  "assets/spares_wasm_bg-Df6Z8Yjv.wasm",
  "assets/typst_ts_renderer_bg-CjkAhSVj.wasm",
  "https://cdn.jsdelivr.net/npm/@myriaddreamin/typst-ts-web-compiler@0.8.0-rc3/pkg/typst_ts_web_compiler_bg.wasm"
];
// The image occlusion editor's page and the files it loads by URL, whose names aren't hashed
const EDITOR = [
  "svgedit/src/editor/extensions/ext-shapes/shapelib/animal.json",
  "svgedit/src/editor/extensions/ext-shapes/shapelib/arrow.json",
  "svgedit/src/editor/extensions/ext-shapes/shapelib/basic.json",
  "svgedit/src/editor/extensions/ext-shapes/shapelib/dialog_balloon.json",
  "svgedit/src/editor/extensions/ext-shapes/shapelib/electronics.json",
  "svgedit/src/editor/extensions/ext-shapes/shapelib/flowchart.json",
  "svgedit/src/editor/extensions/ext-shapes/shapelib/game.json",
  "svgedit/src/editor/extensions/ext-shapes/shapelib/index.json",
  "svgedit/src/editor/extensions/ext-shapes/shapelib/license-MIT-raphael.txt",
  "svgedit/src/editor/extensions/ext-shapes/shapelib/math.json",
  "svgedit/src/editor/extensions/ext-shapes/shapelib/misc.json",
  "svgedit/src/editor/extensions/ext-shapes/shapelib/music.json",
  "svgedit/src/editor/extensions/ext-shapes/shapelib/object.json",
  "svgedit/src/editor/extensions/ext-shapes/shapelib/raphael_1.json",
  "svgedit/src/editor/extensions/ext-shapes/shapelib/raphael_2.json",
  "svgedit/src/editor/extensions/ext-shapes/shapelib/symbol.json",
  "svgedit/src/editor/extensions/ext-storage/storageDialog.html",
  "svgedit/src/editor/images/add_subpath.svg",
  "svgedit/src/editor/images/align.svg",
  "svgedit/src/editor/images/align_bottom.svg",
  "svgedit/src/editor/images/align_center.svg",
  "svgedit/src/editor/images/align_distrib_horiz.svg",
  "svgedit/src/editor/images/align_distrib_verti.svg",
  "svgedit/src/editor/images/align_left.svg",
  "svgedit/src/editor/images/align_middle.svg",
  "svgedit/src/editor/images/align_right.svg",
  "svgedit/src/editor/images/align_top.svg",
  "svgedit/src/editor/images/anchor_end.svg",
  "svgedit/src/editor/images/anchor_middle.svg",
  "svgedit/src/editor/images/anchor_start.svg",
  "svgedit/src/editor/images/angle.svg",
  "svgedit/src/editor/images/arrow_down.svg",
  "svgedit/src/editor/images/arrow_right.svg",
  "svgedit/src/editor/images/arrow_right_big.svg",
  "svgedit/src/editor/images/blur.svg",
  "svgedit/src/editor/images/bold.svg",
  "svgedit/src/editor/images/box.svg",
  "svgedit/src/editor/images/box_o.svg",
  "svgedit/src/editor/images/c_radius.svg",
  "svgedit/src/editor/images/cancel.svg",
  "svgedit/src/editor/images/circle.svg",
  "svgedit/src/editor/images/clone.svg",
  "svgedit/src/editor/images/close_path.svg",
  "svgedit/src/editor/images/closepath_icons.svg",
  "svgedit/src/editor/images/config.svg",
  "svgedit/src/editor/images/conn.svg",
  "svgedit/src/editor/images/context_menu.svg",
  "svgedit/src/editor/images/cursors/circle_cursor.svg",
  "svgedit/src/editor/images/cursors/ellipse_cursor.svg",
  "svgedit/src/editor/images/cursors/polygon_cursor.svg",
  "svgedit/src/editor/images/cursors/rect_cursor.svg",
  "svgedit/src/editor/images/cursors/square_cursor.svg",
  "svgedit/src/editor/images/cursors/star_cursor.svg",
  "svgedit/src/editor/images/delete.svg",
  "svgedit/src/editor/images/docprop.svg",
  "svgedit/src/editor/images/docprops.svg",
  "svgedit/src/editor/images/editPref.svg",
  "svgedit/src/editor/images/edit_foreign.svg",
  "svgedit/src/editor/images/ellipse.svg",
  "svgedit/src/editor/images/export.svg",
  "svgedit/src/editor/images/eye.svg",
  "svgedit/src/editor/images/eye_dropper.svg",
  "svgedit/src/editor/images/fh_ellipse.svg",
  "svgedit/src/editor/images/fh_rect.svg",
  "svgedit/src/editor/images/fill.svg",
  "svgedit/src/editor/images/flip_horizontal.svg",
  "svgedit/src/editor/images/flip_vertical.svg",
  "svgedit/src/editor/images/fontsize.svg",
  "svgedit/src/editor/images/forwardslash.svg",
  "svgedit/src/editor/images/globe_link.svg",
  "svgedit/src/editor/images/go_down.svg",
  "svgedit/src/editor/images/go_up.svg",
  "svgedit/src/editor/images/grid.svg",
  "svgedit/src/editor/images/group_elements.svg",
  "svgedit/src/editor/images/handle.svg",
  "svgedit/src/editor/images/height.svg",
  "svgedit/src/editor/images/hello_world.svg",
  "svgedit/src/editor/images/image.svg",
  "svgedit/src/editor/images/imagelib.svg",
  "svgedit/src/editor/images/import.svg",
  "svgedit/src/editor/images/importImg.svg",
  "svgedit/src/editor/images/italic.svg",
  "svgedit/src/editor/images/layer_view.svg",
  "svgedit/src/editor/images/leftarrow.svg",
  "svgedit/src/editor/images/leftarrow_o.svg",
  "svgedit/src/editor/images/letter_spacing.svg",
  "svgedit/src/editor/images/library.svg",
  "svgedit/src/editor/images/linecap_butt.svg",
  "svgedit/src/editor/images/linecap_round.svg",
  "svgedit/src/editor/images/linecap_square.svg",
  "svgedit/src/editor/images/linejoin_bevel.svg",
  "svgedit/src/editor/images/linejoin_miter.svg",
  "svgedit/src/editor/images/linejoin_round.svg",
  "svgedit/src/editor/images/link_controls.svg",
  "svgedit/src/editor/images/logo.svg",
  "svgedit/src/editor/images/mcircle.svg",
  "svgedit/src/editor/images/mcircle_o.svg",
  "svgedit/src/editor/images/mkr_markers_dimension.svg",
  "svgedit/src/editor/images/mkr_markers_label.svg",
  "svgedit/src/editor/images/mkr_markers_off.svg",
  "svgedit/src/editor/images/move_bottom.svg",
  "svgedit/src/editor/images/move_top.svg",
  "svgedit/src/editor/images/netlify-dark.svg",
  "svgedit/src/editor/images/new.svg",
  "svgedit/src/editor/images/no_color.svg",
  "svgedit/src/editor/images/node_clone.svg",
  "svgedit/src/editor/images/node_delete.svg",
  "svgedit/src/editor/images/nomarker.svg",
  "svgedit/src/editor/images/ok.svg",
  "svgedit/src/editor/images/opacity.svg",
  "svgedit/src/editor/images/open.svg",
  "svgedit/src/editor/images/open_path.svg",
  "svgedit/src/editor/images/openpath.png",
  "svgedit/src/editor/images/panning.svg",
  "svgedit/src/editor/images/path.svg",
  "svgedit/src/editor/images/pen.svg",
  "svgedit/src/editor/images/pencil.svg",
  "svgedit/src/editor/images/polygon.svg",
  "svgedit/src/editor/images/rect.svg",
  "svgedit/src/editor/images/redo.svg",
  "svgedit/src/editor/images/reorient.svg",
  "svgedit/src/editor/images/reverseslash.svg",
  "svgedit/src/editor/images/rightarrow.svg",
  "svgedit/src/editor/images/rightarrow_o.svg",
  "svgedit/src/editor/images/rotate.svg",
  "svgedit/src/editor/images/save.svg",
  "svgedit/src/editor/images/saveImg.svg",
  "svgedit/src/editor/images/select.svg",
  "svgedit/src/editor/images/select_node.svg",
  "svgedit/src/editor/images/shapelib.svg",
  "svgedit/src/editor/images/source.svg",
  "svgedit/src/editor/images/square.svg",
  "svgedit/src/editor/images/star.svg",
  "svgedit/src/editor/images/star_o.svg",
  "svgedit/src/editor/images/stroke.svg",
  "svgedit/src/editor/images/svg-edit-home.svg",
  "svgedit/src/editor/images/text.svg",
  "svgedit/src/editor/images/text_decoration_linethrough.svg",
  "svgedit/src/editor/images/text_decoration_overline.svg",
  "svgedit/src/editor/images/text_decoration_underline.svg",
  "svgedit/src/editor/images/text_length.svg",
  "svgedit/src/editor/images/textmarker.svg",
  "svgedit/src/editor/images/textmarker_bottom.svg",
  "svgedit/src/editor/images/textmarker_top.svg",
  "svgedit/src/editor/images/to_path.svg",
  "svgedit/src/editor/images/tool_add_subpath.svg",
  "svgedit/src/editor/images/tool_foreign.svg",
  "svgedit/src/editor/images/tool_imagelib.svg",
  "svgedit/src/editor/images/tool_node_clone.svg",
  "svgedit/src/editor/images/tool_node_delete.svg",
  "svgedit/src/editor/images/tool_node_link.svg",
  "svgedit/src/editor/images/tool_openclose_path.svg",
  "svgedit/src/editor/images/tool_placemark.svg",
  "svgedit/src/editor/images/triangle.svg",
  "svgedit/src/editor/images/triangle_o.svg",
  "svgedit/src/editor/images/undo.svg",
  "svgedit/src/editor/images/ungroup.svg",
  "svgedit/src/editor/images/unlink_use.svg",
  "svgedit/src/editor/images/verticalslash.svg",
  "svgedit/src/editor/images/warning.svg",
  "svgedit/src/editor/images/webappfind.svg",
  "svgedit/src/editor/images/width.svg",
  "svgedit/src/editor/images/wireframe.svg",
  "svgedit/src/editor/images/word_spacing.svg",
  "svgedit/src/editor/images/xmark.svg",
  "svgedit/src/editor/images/zoom.svg",
  "svgedit/src/editor/index.html"
];
// A device that keeps a copy of the collection needs those too, such as spares_wasm, to work
// offline after an update, so it caches them with the page, and the editor with this build's page
// so image occlusions can be inserted offline. The app marks such a device with this cache (see
// src/local/copy.ts).
const LOCAL_COPY_MARKER = "spares-local-copy";

// Build files have hashed names, so they never change and are kept across builds until the build
// that drops them takes over. The page itself is replaced on every build.
const ASSETS_CACHE = "spares-assets";
const PAGE_CACHE = `spares-page-${BUILD}`;
// Typst packages are versioned, so they never change either
const PACKAGES_CACHE = "spares-typst-packages";
const PACKAGES_ORIGIN = "https://packages.typst.org";
// Likewise Typst's fonts, which the compiler loads from a versioned URL (see src/typst/compiler.ts)
const FONTS_CACHE = "spares-typst-fonts";
const FONTS_URL = "https://cdn.jsdelivr.net/gh/typst/typst-assets@";

const PAGE_URL = new URL("index.html", self.registration.scope).href;
// The demo's collection, which src/local/demo.ts keeps in the copy's caches itself
const DEMO_DATA_URL = new URL("demo/", self.registration.scope).href;
const precacheUrls = PRECACHE.map(
  (path) => new URL(path, self.registration.scope).href,
);
const pageFileUrls = PAGE_FILES.map(
  (path) => new URL(path, self.registration.scope).href,
);
const keepUrls = KEEP.map(
  (path) => new URL(path, self.registration.scope).href,
);
const editorUrls = EDITOR.map(
  (path) => new URL(path, self.registration.scope).href,
);

self.addEventListener("install", (event) => {
  event.waitUntil(
    (async () => {
      const page = await caches.open(PAGE_CACHE);
      const pageTargets = pageFileUrls.includes(PAGE_URL)
        ? pageFileUrls
        : [PAGE_URL, ...pageFileUrls];
      await page.addAll(
        pageTargets.map((url) => new Request(url, { cache: "reload" })),
      );
      const localCopy = (await caches.keys()).some((name) =>
        name.startsWith(LOCAL_COPY_MARKER + ":"),
      );
      if (localCopy) await cacheEditor(page);
      const assets = await caches.open(ASSETS_CACHE);
      const cached = new Set(
        (await assets.keys()).map((request) => request.url),
      );
      const urls = localCopy ? [...precacheUrls, ...keepUrls] : precacheUrls;
      await assets.addAll(
        urls.filter((url) => url !== PAGE_URL && !cached.has(url)),
      );
    })(),
  );
});

// A new build takes over once no page uses the old one, so the old page can still load its
// lazily loaded chunks until then. That is also when the files only the old build used are dropped.
self.addEventListener("activate", (event) => {
  event.waitUntil(
    (async () => {
      for (const name of await caches.keys()) {
        if (name.startsWith("spares-page-") && name !== PAGE_CACHE)
          await caches.delete(name);
      }
      const assets = await caches.open(ASSETS_CACHE);
      const current = new Set([...precacheUrls, ...keepUrls]);
      for (const request of await assets.keys()) {
        // Other files cached when first loaded (e.g. files without a hash in their name) are dropped
        // too, and fetched again the next time they are needed.
        if (!current.has(request.url)) await assets.delete(request);
      }
      await self.clients.claim();
    })(),
  );
});

self.addEventListener("message", (event) => {
  if (event.data === "skipWaiting") self.skipWaiting();
  // From a page that set up a copy of the collection
  if (event.data === "cacheLocalCopy") {
    event.waitUntil(
      (async () => {
        const assets = await caches.open(ASSETS_CACHE);
        const cached = new Set(
          (await assets.keys()).map((request) => request.url),
        );
        await assets.addAll(keepUrls.filter((url) => !cached.has(url)));
        await cacheEditor(await caches.open(PAGE_CACHE));
      })(),
    );
  }
});

self.addEventListener("fetch", (event) => {
  const { request } = event;
  if (request.method !== "GET") return;
  const url = new URL(request.url);

  if (url.origin === PACKAGES_ORIGIN) {
    event.respondWith(cacheFirst(PACKAGES_CACHE, request));
    return;
  }
  if (request.url.startsWith(FONTS_URL)) {
    event.respondWith(cacheFirst(FONTS_CACHE, request));
    return;
  }
  // Kept files of other origins, such as the demo's Typst compiler on jsDelivr (see vite.config.ts)
  if (keepUrls.includes(request.url)) {
    event.respondWith(cacheFirst(ASSETS_CACHE, request));
    return;
  }
  if (url.origin !== self.location.origin) return;
  // The server's data, which the app caches itself, and pandoc.wasm, which a device that keeps a
  // copy keeps itself (see src/local/pandoc.ts)
  if (
    url.pathname.startsWith("/api/") ||
    url.pathname.startsWith("/files/") ||
    url.pathname.startsWith("/pandoc/") ||
    url.href.startsWith(DEMO_DATA_URL)
  )
    return;

  if (request.mode === "navigate") {
    event.respondWith(navigate(request));
    return;
  }
  event.respondWith(cacheFirst(ASSETS_CACHE, request));
});

/**
 * The page from the server when online, so a new build is picked up, and this build's page
 * otherwise. Every app route is served the same page, which routes on the client.
 */
async function navigate(request) {
  try {
    return await fetch(request);
  } catch (error) {
    // The image occlusion editor is its own page, whose settings are in its query, and is available
    // offline only on a device that keeps a copy
    const editor = new URL(request.url).pathname.startsWith("/svgedit/");
    // Only this build's pages: other caches have other responses at app routes, such as the
    // marker of a device that keeps a copy at `/`
    const cached = await caches.match(request, {
      cacheName: PAGE_CACHE,
      ignoreSearch: editor,
    });
    if (cached) return cached;
    if (!editor) {
      const page = await caches.match(PAGE_URL, { cacheName: PAGE_CACHE });
      if (page) return page;
    }
    throw error;
  }
}

/** The editor's files, which change with the build since their names aren't hashed. */
async function cacheEditor(page) {
  const cached = new Set((await page.keys()).map((request) => request.url));
  await page.addAll(
    editorUrls
      .filter((url) => !cached.has(url))
      .map((url) => new Request(url, { cache: "no-cache" })),
  );
}

async function cacheFirst(cacheName, request) {
  // Check this build's page cache first so unhashed root files (manifest, icons, build.json) and
  // editor assets are served from the active build before falling back to shared hashed assets.
  const pageCached = await caches.match(request, { cacheName: PAGE_CACHE });
  if (pageCached) return pageCached;
  const cache = await caches.open(cacheName);
  const cached = await cache.match(request);
  if (cached) return cached;
  const response = await fetch(request);
  if (response.ok) await cache.put(request, response.clone());
  return response;
}
