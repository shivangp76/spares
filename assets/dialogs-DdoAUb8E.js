import{B as e,D as t,E as n,G as r,H as i,Q as a,W as o,X as s,Y as c,Z as l,a as u,et as d,f as ee,l as f,n as p,o as m,q as h,r as g,rt as _,t as v,v as y,w as b,y as x}from"./svgcanvas-DNwYa02L.js";var S=Symbol(`previousBodyStyleOverflow`),C=Symbol(`previousDocumentMarginRight`);function w(e){return class extends e{get[n](){return Object.assign(super[n]||{},{role:`dialog`})}[i](e){let t=!1;return e.key===`Escape`&&(this.close({canceled:`Escape`}),t=!0),t||super[i]&&super[i](e)||!1}[r](e){if(super[r]&&super[r](e),e.opened){if(this[l].opened&&document.documentElement){let e=document.documentElement.clientWidth,t=window.innerWidth-e;this[S]=document.body.style.overflow,this[C]=t>0?document.documentElement.style.marginRight:null,document.body.style.overflow=`hidden`,t>0&&(document.documentElement.style.marginRight=`${t}px`)}else this[S]!=null&&(document.body.style.overflow=this[S],this[S]=null),this[C]!=null&&(document.documentElement.style.marginRight=this[C],this[C]=null)}if(e.role){let{role:e}=this[l];this.setAttribute(`role`,e)}}get role(){return super.role}set role(e){super.role=e,this[h]||this[c]({role:e})}}}var T=Symbol(`wrap`),E=Symbol(`wrappingFocus`);function D(n){class a extends n{[i](t){let n=x(this[s]);if(n){let r=document.activeElement&&(document.activeElement===n||document.activeElement.contains(n)),i=this[s].activeElement,a=i&&(i===n||y(i,n));(r||a)&&t.key===`Tab`&&t.shiftKey&&(this[E]=!0,this[e].focusCatcher.focus(),this[E]=!1)}return super[i]&&super[i](t)||!1}[r](n){super[r]&&super[r](n),this[t]&&this[e].focusCatcher.addEventListener(`focus`,()=>{if(!this[E]){let e=x(this[s]);e&&e.focus()}})}[T](e){let t=_.html`
        <style>
          #focusCapture {
            display: flex;
            height: 100%;
            overflow: hidden;
            width: 100%;
          }

          #focusCaptureContainer {
            align-items: center;
            display: flex;
            flex: 1;
            flex-direction: column;
            justify-content: center;
            position: relative;
          }
        </style>
        <div id="focusCapture">
          <div id="focusCaptureContainer"></div>
          <div id="focusCatcher" tabindex="0"></div>
        </div>
      `,n=t.getElementById(`focusCaptureContainer`);n&&(e.replaceWith(t),n.append(e))}}return a}D.wrap=T;var O=class extends m{constructor(){super(),`PointerEvent`in window||this.addEventListener(`touchmove`,e=>{e.touches.length===1&&e.preventDefault()})}},te=w(D(f(u))),k=class extends te{get[n](){return Object.assign(super[n],{backdropPartType:O,tabIndex:-1})}get[d](){let e=super[d],t=e.content.querySelector(`#frame`);return this[D.wrap](t),e.content.append(_.html`
        <style>
          :host {
            display: inline-flex;
            flex-direction: column;
            height: 100%;
            left: 0;
            pointer-events: initial;
            top: 0;
            width: 100%;
          }
        </style>
      `),e}},A=class extends O{get[d](){let e=super[d];return e.content.append(_.html`
        <style>
          :host {
            background: rgba(0, 0, 0, 0.2);
          }
        </style>
      `),e}};function j(e){return class extends e{get[n](){return Object.assign(super[n]||{},{backdropPartType:A,framePartType:p})}}}var M=class extends j(k){},N=class extends M{};customElements.define(`elix-dialog`,N);var P=`<style>
    :not(:defined) {
        display: none;
    }

    /* Force the scroll bar to appear so we see it hide when overlay opens. */
    body::-webkit-scrollbar {
        background: lightgray;
    }

    body::-webkit-scrollbar-thumb {
        background: darkgray;
    }

    #svg_docprops #svg_docprops_container {
        padding: 10px;
        background-color: #5a6162;
        color: #c5c5c5;
        border: 1px outset #777;
        opacity: 1.0;
        font-family: Verdana, Helvetica, sans-serif;
        font-size: .8em;
        z-index: 20001;
    }

    #svg_docprops .error {
        border: 1px solid red;
        padding: 3px;
    }

    #svg_docprops #resolution {
        max-width: 14em;
    }

    #tool_docprops_back {
        margin-left: 1em;
        overflow: auto;
    }

    #svg_docprops_container #svg_docprops_docprops {
        float: left;
        width: 221px;
        margin: 5px .7em;
        overflow: hidden;
    }

    #svg_docprops legend {
        max-width: 195px;
    }

    #svg_docprops_docprops>legend {
        font-weight: bold;
        font-size: 1.1em;
    }

    #svg_docprops_container fieldset {
        padding: 5px;
        margin: 5px;
        border: 1px solid #DDD;
    }

    #svg_docprops_container label {
        display: block;
        margin: .5em;
    }
</style>
<elix-dialog id="svg_docprops" aria-label="Sample dialog" closed>
    <div id="svg_docprops_container">
        <div id="tool_docprops_back" class="toolbar_button">
            <button id="tool_docprops_save"></button>
            <button id="tool_docprops_cancel"></button>
        </div>
        <fieldset id="svg_docprops_docprops">
            <legend id="svginfo_image_props"></legend>
            <label>
                <span id="svginfo_title"></span>
                <input type="text" id="canvas_title" />
            </label>
            <fieldset id="change_resolution">
                <legend id="svginfo_dim"></legend>
                <label>
                    <span id="svginfo_width"></span>
                    <input type="text" id="canvas_width" size="6" />
                </label>
                <label>
                    <span id="svginfo_height"></span>
                    <input type="text" id="canvas_height" size="6" />
                </label>
                <label>
                    <select id="resolution">
                        <option id="selectedPredefined" selected="selected"></option>
                        <option>640x480</option>
                        <option>800x600</option>
                        <option>1024x768</option>
                        <option>1280x960</option>
                        <option>1600x1200</option>
                        <option id="fitToContent" value="content"></option>
                    </select>
                </label>
            </fieldset>
            <fieldset id="image_save_opts">
                <legend id="includedImages"></legend>
                <label>
                    <input type="radio" id="image_embed" name="image_opt" value="embed" checked="checked" />
                    <span id="image_opt_embed"></span>
                </label>
                <label>
                    <input type="radio" id="image_ref" name="image_opt" value="ref" />
                    <span id="image_opt_ref"></span>
                </label>
            </fieldset>
        </fieldset>
    </div>
</elix-dialog>`,{isValidUnit:F}=v,I=document.createElement(`template`);I.innerHTML=P;var L=class extends HTMLElement{constructor(){super(),this.eventlisten=!1,this._shadowRoot=this.attachShadow({mode:`open`}),this._shadowRoot.append(I.content.cloneNode(!0)),this.$saveBtn=this._shadowRoot.querySelector(`#tool_docprops_save`),this.$cancelBtn=this._shadowRoot.querySelector(`#tool_docprops_cancel`),this.$resolution=this._shadowRoot.querySelector(`#resolution`),this.$canvasTitle=this._shadowRoot.querySelector(`#canvas_title`),this.$canvasWidth=this._shadowRoot.querySelector(`#canvas_width`),this.$canvasHeight=this._shadowRoot.querySelector(`#canvas_height`),this.$imageOptEmbed=this._shadowRoot.querySelector(`#image_embed`),this.$imageOptRef=this._shadowRoot.querySelector(`#image_ref`),this.$dialog=this._shadowRoot.querySelector(`#svg_docprops`)}init(e){this.setAttribute(`common-ok`,e.t(`common.ok`)),this.setAttribute(`common-cancel`,e.t(`common.cancel`)),this.setAttribute(`config-image_props`,e.t(`config.image_props`)),this.setAttribute(`config-doc_title`,e.t(`config.doc_title`)),this.setAttribute(`config-doc_dims`,e.t(`config.doc_dims`)),this.setAttribute(`common-width`,e.t(`common.width`)),this.setAttribute(`common-height`,e.t(`common.height`)),this.setAttribute(`config-select_predefined`,e.t(`config.select_predefined`)),this.setAttribute(`tools-fit-to-content`,e.t(`tools.fitToContent`)),this.setAttribute(`config-included_images`,e.t(`config.included_images`)),this.setAttribute(`config-image_opt_embed`,e.t(`config.image_opt_embed`)),this.setAttribute(`config-image_opt_ref`,e.t(`config.image_opt_ref`))}static get observedAttributes(){return[`title`,`width`,`height`,`save`,`dialog`,`embed`,`common-ok`,`common-cancel`,`config-image_props`,`config-doc_title`,`config-doc_dims`,`common-width`,`common-height`,`config-select_predefined`,`tools-fit-to-content`,`config-included_images`,`config-image_opt_embed`,`config-image_opt_ref`]}attributeChangedCallback(e,t,n){if(t===n)return;let r;switch(e){case`title`:this.$canvasTitle.value=n;break;case`width`:n===`fit`?(this.$canvasWidth.removeAttribute(`disabled`),this.$canvasWidth.value=100,this.$canvasHeight.removeAttribute(`disabled`),this.$canvasHeight.value=100):this.$canvasWidth.value=n;break;case`height`:n===`fit`?(this.$canvasWidth.removeAttribute(`disabled`),this.$canvasWidth.value=100,this.$canvasHeight.removeAttribute(`disabled`),this.$canvasHeight.value=100):this.$canvasHeight.value=n;break;case`dialog`:this.eventlisten&&(n===`open`?this.$dialog.open():this.$dialog.close());break;case`save`:n===`ref`?(this.$imageOptEmbed.setAttribute(`checked`,!1),this.$imageOptRef.setAttribute(`checked`,!0)):(this.$imageOptEmbed.setAttribute(`checked`,!0),this.$imageOptRef.setAttribute(`checked`,!1));break;case`embed`:if(n.includes(`one`)){let e=n.split(`|`);e.length>1&&(this._shadowRoot.querySelector(`#image_opt_embed`).setAttribute(`title`,e[1]),this._shadowRoot.querySelector(`#image_opt_embed`).setAttribute(`disabled`,`disabled`),this._shadowRoot.querySelector(`#image_opt_embed`).style.color=`#666`)}break;case`common-ok`:this.$saveBtn.textContent=n;break;case`common-cancel`:this.$cancelBtn.textContent=n;break;case`config-image_props`:r=this._shadowRoot.querySelector(`#svginfo_image_props`),r.textContent=n;break;case`config-doc_title`:r=this._shadowRoot.querySelector(`#svginfo_title`),r.textContent=n;break;case`config-doc_dims`:r=this._shadowRoot.querySelector(`#svginfo_dim`),r.textContent=n;break;case`common-width`:r=this._shadowRoot.querySelector(`#svginfo_width`),r.textContent=n;break;case`common-height`:r=this._shadowRoot.querySelector(`#svginfo_height`),r.textContent=n;break;case`config-select_predefined`:r=this._shadowRoot.querySelector(`#selectedPredefined`),r.textContent=n;break;case`tools-fit-to-content`:r=this._shadowRoot.querySelector(`#fitToContent`),r.textContent=n;break;case`config-included_images`:r=this._shadowRoot.querySelector(`#includedImages`),r.textContent=n;break;case`config-image_opt_embed`:r=this._shadowRoot.querySelector(`#image_opt_embed`),r.textContent=n;break;case`config-image_opt_ref`:r=this._shadowRoot.querySelector(`#image_opt_ref`),r.textContent=n;break;default:super.attributeChangedCallback(e,t,n)}}get title(){return this.getAttribute(`title`)}set title(e){this.setAttribute(`title`,e)}get width(){return this.getAttribute(`width`)}set width(e){this.setAttribute(`width`,e)}get height(){return this.getAttribute(`height`)}set height(e){this.setAttribute(`height`,e)}get save(){return this.getAttribute(`save`)}set save(e){this.setAttribute(`save`,e)}get dialog(){return this.getAttribute(`dialog`)}set dialog(e){this.setAttribute(`dialog`,e)}get embed(){return this.getAttribute(`embed`)}set embed(e){this.setAttribute(`embed`,e)}connectedCallback(){let e=e=>{if(!e.target.selectedIndex)this.$canvasWidth.value===`fit`&&(this.$canvasWidth.removeAttribute(`disabled`),this.$canvasWidth.value=100,this.$canvasHeight.removeAttribute(`disabled`),this.$canvasHeight.value=100);else if(e.target.value===`content`)this.$canvasWidth.setAttribute(`disabled`,`disabled`),this.$canvasWidth.value=`fit`,this.$canvasHeight.setAttribute(`disabled`,`disabled`),this.$canvasHeight.value=`fit`;else{let t=e.target.value.split(`x`);this.$canvasWidth.value=t[0],this.$canvasWidth.removeAttribute(`disabled`),this.$canvasHeight.value=t[1],this.$canvasHeight.removeAttribute(`disabled`)}},t=()=>{let e=``,t=this.$canvasWidth.value,n=this.$canvasHeight.value;t!==`fit`&&!F(`width`,t)?this.$canvasWidth.parentElement.classList.add(`error`):this.$canvasWidth.parentElement.classList.remove(`error`),n!==`fit`&&!F(`height`,t)?this.$canvasHeight.parentElement.classList.add(`error`):this.$canvasHeight.parentElement.classList.remove(`error`),this.$imageOptEmbed.getAttribute(`checked`)===`true`&&(e=`embed`),this.$imageOptRef.getAttribute(`checked`)===`true`&&(e=`ref`);let r=new CustomEvent(`change`,{detail:{title:this.$canvasTitle.value,w:this.$canvasWidth.value,h:this.$canvasHeight.value,save:e,dialog:`close`}});this.$canvasWidth.removeAttribute(`disabled`),this.$canvasHeight.removeAttribute(`disabled`),this.$resolution.selectedIndex=0,this.dispatchEvent(r)},n=()=>{let e=new CustomEvent(`change`,{detail:{dialog:`closed`}});this.$canvasWidth.removeAttribute(`disabled`),this.$canvasHeight.removeAttribute(`disabled`),this.$resolution.selectedIndex=0,this.dispatchEvent(e)};this.$resolution.addEventListener(`change`,e),svgEditor.$click(this.$saveBtn,t),svgEditor.$click(this.$cancelBtn,n),this.$dialog.addEventListener(`close`,n),this.eventlisten=!0}};customElements.define(`se-img-prop-dialog`,L);var R=`<style>
    :not(:defined) {
        display: none;
    }

    /* Force the scroll bar to appear so we see it hide when overlay opens. */
    body::-webkit-scrollbar {
        background: lightgray;
    }

    body::-webkit-scrollbar-thumb {
        background: darkgray;
    }

    .toolbar_button button {
        border: 1px solid #dedede;
        line-height: 130%;
        float: left;
        background: #E8E8E8 none;
        padding: 5px 10px 5px 7px;
        /* Firefox */
        line-height: 17px;
        /* Safari */
        margin: 5px 20px 0 0;
        border: 1px var(--border-color) solid;
        border-top-color: #FFF;
        border-left-color: #FFF;
        border-radius: 5px;
        -moz-border-radius: 5px;
        -webkit-border-radius: 5px;
        cursor: pointer;
    }

    .toolbar_button button:hover {
        border: 1px #e0a874 solid;
        border-top-color: #fcd9ba;
        border-left-color: #fcd9ba;
        background-color: #FFC;
    }

    .toolbar_button button:active {
        background-color: #F4E284;
        border-left: 1px solid #663300;
        border-top: 1px solid #663300;
    }

    .toolbar_button button .svg_icon {
        margin: 0 3px -3px 0 !important;
        padding: 0;
        border: none;
        width: 16px;
        height: 16px;
    }

    .color_block {
        top: 0;
        left: 0;
    }

    .color_block svg {
        display: block;
    }

    #bg_blocks {
        overflow: auto;
        margin-left: 30px;
    }

    #bg_blocks .color_block {
        position: static;
    }

    #svginfo_bg_note {
        font-size: .9em;
        font-style: italic;
        color: #444;
    }

    #svg_prefs #svg_prefs_container {
        padding: 10px;
        background-color: #5a6162;
        color: #c5c5c5;
        border: 1px outset #777;
        opacity: 1.0;
        font-family: Verdana, Helvetica, sans-serif;
        font-size: .8em;
        z-index: 20001;
    }

    #tool_prefs_back {
        margin-left: 1em;
        overflow: auto;
    }

    #tool_prefs_save {
        width: 30%;
        background-color: #c79605;
        margin-left: 20%;
    }

    #tool_prefs_cancel {
        width: 30%;
        background-color: #c8c8c8;
    }

    #svg_prefs #svg_docprops_prefs {
        float: left;
        width: 221px;
        margin: 5px .7em;
        overflow: hidden;
    }

    #svg_prefs_container fieldset+fieldset {
        float: right;
    }

    #svg_prefs legend {
        max-width: 195px;
    }

    #svg_prefs_container>fieldset>legend {
        font-weight: bold;
        font-size: 1.1em;
    }

    #svg_prefs fieldset {
        padding: 5px;
        margin: 5px;
        border: 1px solid #DDD;
    }

    #svg_prefs_container label {
        display: block;
        margin: .5em;
    }

    #svg_prefs_container div.color_block {
        float: left;
        margin: 2px;
        padding: 20px;
        border: 1px solid #6f6f6f;
    }

    #change_background div.cur_background {
        border: 2px solid blue;
        padding: 19px;
    }

    #canvas_bg_url {
        display: block;
        width: 96%;
    }

    #svg_prefs button {
        margin-top: 0;
        margin-bottom: 5px;
    }
</style>
<elix-dialog id="svg_prefs" aria-label="Editor Preferences" closed>
    <div id="svg_prefs_container">
        <div id="tool_prefs_back" class="toolbar_button">
            <button id="tool_prefs_save"></button>
            <button id="tool_prefs_cancel"></button>
        </div>
        <fieldset>
            <legend id="svginfo_editor_prefs"></legend>
            <label>
                <span id="svginfo_lang"></span>
                <select id="lang_select">
                    <option id="lang_ar" value="ar">العربية</option>
                    <option id="lang_cs" value="cs">Čeština</option>
                    <option id="lang_de" value="de">Deutsch</option>
                    <option id="lang_en" value="en" selected="selected">English</option>
                    <option id="lang_es" value="es">Español</option>
                    <option id="lang_fa" value="fa">فارسی</option>
                    <option id="lang_fr" value="fr">Français</option>
                    <option id="lang_fy" value="fy">Frysk</option>
                    <option id="lang_hi" value="hi">हिन्दी, हिंदी</option>
                    <option id="lang_it" value="it">Italiano</option>
                    <option id="lang_ja" value="ja">日本語</option>
                    <option id="lang_nl" value="nl">Nederlands</option>
                    <option id="lang_pl" value="pl">Polski</option>
                    <option id="lang_pt-BR" value="pt-BR">Português (BR)</option>
                    <option id="lang_ro" value="ro">Română</option>
                    <option id="lang_ru" value="ru">Русский</option>
                    <option id="lang_sk" value="sk">Slovenčina</option>
                    <option id="lang_sl" value="sl">Slovenščina</option>
                    <option id="lang_sv" value="sv">Svenska</option>
                    <option id="lang_tr" value="tr">Türkçe</option>
                    <option id="lang_uk" value="uk">Українська</option>
                    <option id="lang_zh-CN" value="zh-CN">简体中文</option>
                    <option id="lang_zh-TW" value="zh-TW">繁體中文</option>
                </select>
            </label>
            <fieldset id="change_background">
                <legend id="svginfo_change_background"></legend>
                <div id="bg_blocks"></div>
                <label>
                    <span id="svginfo_bg_url"></span>
                    <input type="text" id="canvas_bg_url" />
                </label>
                <p id="svginfo_bg_note"></p>
            </fieldset>
            <fieldset id="change_grid">
                <legend id="svginfo_grid_settings"></legend>
                <label for="svginfo_snap_onoff">
                    <span id="svginfo_snap_onoff"></span>
                    <input type="checkbox" value="snapping_on" id="grid_snapping_on" />
                </label>
                <label for="grid_snapping_step">
                    <span id="svginfo_snap_step"></span>
                    <input type="text" id="grid_snapping_step" size="3" value="10" />
                </label>
                <label>
                    <span id="svginfo_grid_color"></span>
                    <input type="text" id="grid_color" size="3" value="#000" />
                </label>
            </fieldset>
            <fieldset id="units_rulers">
                <legend id="svginfo_units_rulers"></legend>
                <label>
                    <span id="svginfo_rulers_onoff"></span>
                    <input id="show_rulers" type="checkbox" value="show_rulers" checked="checked" />
                </label>
                <label>
                    <span id="svginfo_unit"></span>
                    <select id="base_unit">
                        <option value="px">Pixels</option>
                        <option value="cm">Centimeters</option>
                        <option value="mm">Millimeters</option>
                        <option value="in">Inches</option>
                        <option value="pt">Points</option>
                        <option value="pc">Picas</option>
                        <option value="em">Ems</option>
                        <option value="ex">Exs</option>
                    </select>
                </label>
            </fieldset>
        </fieldset>
    </div>
</elix-dialog>
`,z=document.createElement(`template`);z.innerHTML=R;var B=class extends HTMLElement{constructor(){super(),this.colorBlocks=[`#FFF`,`#888`,`#000`,`chessboard`],this._shadowRoot=this.attachShadow({mode:`open`}),this._shadowRoot.append(z.content.cloneNode(!0)),this.$dialog=this._shadowRoot.querySelector(`#svg_prefs`),this.$saveBtn=this._shadowRoot.querySelector(`#tool_prefs_save`),this.$cancelBtn=this._shadowRoot.querySelector(`#tool_prefs_cancel`),this.$langSelect=this._shadowRoot.querySelector(`#lang_select`),this.$bgBlocks=this._shadowRoot.querySelector(`#bg_blocks`),this.$bgURL=this._shadowRoot.querySelector(`#canvas_bg_url`),this.$gridSnappingOn=this._shadowRoot.querySelector(`#grid_snapping_on`),this.$gridSnappingStep=this._shadowRoot.querySelector(`#grid_snapping_step`),this.$gridColor=this._shadowRoot.querySelector(`#grid_color`),this.$showRulers=this._shadowRoot.querySelector(`#show_rulers`),this.$baseUnit=this._shadowRoot.querySelector(`#base_unit`)}init(e){this.setAttribute(`common-ok`,e.t(`common.ok`)),this.setAttribute(`common-cancel`,e.t(`common.cancel`)),this.setAttribute(`config-editor_prefs`,e.t(`config.editor_prefs`)),this.setAttribute(`config-language`,e.t(`config.language`)),this.setAttribute(`config-background`,e.t(`config.background`)),this.setAttribute(`common-url`,e.t(`common.url`)),this.setAttribute(`config-editor_bg_note`,e.t(`config.editor_bg_note`)),this.setAttribute(`config-grid`,e.t(`config.grid`)),this.setAttribute(`config-snapping_onoff`,e.t(`config.snapping_onoff`)),this.setAttribute(`config-snapping_stepsize`,e.t(`config.snapping_stepsize`)),this.setAttribute(`config-grid_color`,e.t(`config.grid_color`)),this.setAttribute(`config-units_and_rulers`,e.t(`config.units_and_rulers`)),this.setAttribute(`config-show_rulers`,e.t(`config.show_rulers`)),this.setAttribute(`config-base_unit`,e.t(`config.base_unit`))}static get observedAttributes(){return[`dialog`,`lang`,`canvasbg`,`bgurl`,`gridsnappingon`,`gridsnappingstep`,`gridcolor`,`showrulers`,`baseunit`,`common-ok`,`common-cancel`,`config-editor_prefs`,`config-language`,`config-background`,`common-url`,`config-editor_bg_note`,`config-grid`,`config-snapping_onoff`,`config-snapping_stepsize`,`config-grid_color`,`config-units_and_rulers`,`config-show_rulers`,`config-base_unit`]}attributeChangedCallback(e,t,n){if(t===n)return;let r=this.$bgBlocks.querySelectorAll(`div`),i=`cur_background`,a;switch(e){case`dialog`:n===`open`?this.$dialog.open():this.$dialog.close();break;case`lang`:this.$langSelect.value=n;break;case`canvasbg`:n?r.forEach(function(e){e.dataset.bgColor===n?e.classList.add(i):e.classList.remove(i)}):r.length>0&&r[0].classList.add(i);break;case`bgurl`:this.$bgURL.value=n;break;case`gridsnappingon`:n===`true`?this.$gridSnappingOn.checked=!0:n===`false`&&(this.$gridSnappingOn.checked=!1);break;case`gridsnappingstep`:this.$gridSnappingStep.value=n;break;case`gridcolor`:this.$gridColor.value=n;break;case`showrulers`:n===`true`?this.$showRulers.checked=!0:n===`false`&&(this.$showRulers.checked=!1);break;case`baseunit`:this.$baseUnit.value=n;break;case`common-ok`:this.$saveBtn.textContent=n;break;case`common-cancel`:this.$cancelBtn.textContent=n;break;case`config-editor_prefs`:a=this._shadowRoot.querySelector(`#svginfo_editor_prefs`),a.textContent=n;break;case`config-language`:a=this._shadowRoot.querySelector(`#svginfo_lang`),a.textContent=n;break;case`config-background`:a=this._shadowRoot.querySelector(`#svginfo_change_background`),a.textContent=n;break;case`common-url`:a=this._shadowRoot.querySelector(`#svginfo_bg_url`),a.textContent=n;break;case`config-editor_bg_note`:a=this._shadowRoot.querySelector(`#svginfo_bg_note`),a.textContent=n;break;case`config-grid`:a=this._shadowRoot.querySelector(`#svginfo_grid_settings`),a.textContent=n;break;case`config-snapping_onoff`:a=this._shadowRoot.querySelector(`#svginfo_snap_onoff`),a.textContent=n;break;case`config-snapping_stepsize`:a=this._shadowRoot.querySelector(`#svginfo_snap_step`),a.textContent=n;break;case`config-grid_color`:a=this._shadowRoot.querySelector(`#svginfo_grid_color`),a.textContent=n;break;case`config-units_and_rulers`:a=this._shadowRoot.querySelector(`#svginfo_units_rulers`),a.textContent=n;break;case`config-show_rulers`:a=this._shadowRoot.querySelector(`#svginfo_rulers_onoff`),a.textContent=n;break;case`config-base_unit`:a=this._shadowRoot.querySelector(`#svginfo_unit`),a.textContent=n;break;default:super.attributeChangedCallback(e,t,n)}}get lang(){return this.getAttribute(`lang`)}set lang(e){this.setAttribute(`lang`,e)}get canvasbg(){return this.getAttribute(`canvasbg`)}set canvasbg(e){this.setAttribute(`canvasbg`,e)}get bgurl(){return this.getAttribute(`bgurl`)}set bgurl(e){this.setAttribute(`bgurl`,e)}get dialog(){return this.getAttribute(`dialog`)}set dialog(e){this.setAttribute(`dialog`,e)}get gridsnappingon(){return this.getAttribute(`gridsnappingon`)}set gridsnappingon(e){this.setAttribute(`gridsnappingon`,e)}get gridsnappingstep(){return this.getAttribute(`gridsnappingstep`)}set gridsnappingstep(e){this.setAttribute(`gridsnappingstep`,e)}get gridcolor(){return this.getAttribute(`gridcolor`)}set gridcolor(e){this.setAttribute(`gridcolor`,e)}get showrulers(){return this.getAttribute(`showrulers`)}set showrulers(e){this.setAttribute(`showrulers`,e)}get baseunit(){return this.getAttribute(`baseunit`)}set baseunit(e){this.setAttribute(`baseunit`,e)}connectedCallback(){let e=()=>{let e=new CustomEvent(`change`,{detail:{dialog:`closed`}});this.dispatchEvent(e)},t=()=>{let e=this.$bgBlocks.querySelector(`.cur_background`).dataset.bgColor||`#FFF`,t=new CustomEvent(`change`,{detail:{lang:this.$langSelect.value,dialog:`close`,bgcolor:e,bgurl:this.$bgURL.value,gridsnappingon:this.$gridSnappingOn.checked,gridsnappingstep:this.$gridSnappingStep.value,showrulers:this.$showRulers.checked,baseunit:this.$baseUnit.value}});this.dispatchEvent(t)},n=this;this.colorBlocks.forEach(function(e){let t=document.createElement(`div`);e===`chessboard`?(t.dataset.bgColor=e,t.style.backgroundImage=`url(data:image/gif;base64,R0lGODlhEAAQAIAAAP///9bW1iH5BAAAAAAALAAAAAAQABAAAAIfjG+gq4jM3IFLJgpswNly/XkcBpIiVaInlLJr9FZWAQA7)`,t.classList.add(`color_block`)):(t.dataset.bgColor=e,t.style.backgroundColor=e,t.classList.add(`color_block`)),n.$bgBlocks.append(t)});let r=this.$bgBlocks.querySelectorAll(`div`),i=`cur_background`;r.forEach(function(e){svgEditor.$click(e,function(){r.forEach(e=>e.classList.remove(i)),e.classList.add(i)})}),svgEditor.$click(this.$saveBtn,t),svgEditor.$click(this.$cancelBtn,e),this.$dialog.addEventListener(`close`,e)}};customElements.define(`se-edit-prefs-dialog`,B);var V=`<style>
    :not(:defined) {
        display: none;
    }

    /* Force the scroll bar to appear so we see it hide when overlay opens. */
    body::-webkit-scrollbar {
        background: lightgray;
    }

    body::-webkit-scrollbar-thumb {
        background: darkgray;
    }

    #svg_source_editor #svg_source_container {
        background-color: #5a6162;
        color: #c5c5c5;
        opacity: 1.0;
        text-align: center;
        border: 1px outset #777;
        z-index: 6;
    }

    #save_output_btns {
        display: none;
        text-align: left;
    }

    #save_output_btns p {
        margin: .5em 1.5em;
        display: inline-block;
    }

    #svg_source_editor form {
        width: 100%;
    }

    #svg_source_editor #svg_source_textarea {
        padding: 5px;
        font-size: 12px;
        min-height: 200px;
        width: 95%;
        height: 95%;
    }

    #svg_source_editor #tool_source_back {
        text-align: left;
        height: 30px;
    }

    #tool_source_save {
        width: 20%;
        background-color: #c79605;
        margin-left: 30%;
        margin-top: 5px;
    }
    
    #tool_source_dynamic {
        cursor: pointer;
    }
    
    .tool_label {
        cursor: pointer;
        margin: 5px 0;
        display: inline-block;
        -webkit-user-select: none;
        -moz-user-select: none;
        -ms-user-select: none;
        user-select: none;
    }

    #tool_source_cancel {
        width: 20%;
        background-color: #c8c8c8;
    }
</style>
<elix-dialog id="svg_source_editor" aria-label="SVG Source Editor" closed>
    <div id="svg_source_container">
        <div id="tool_source_back" class="toolbar_button">
            <button id="tool_source_save"></button>
            <button id="tool_source_cancel"></button>
        </div>
        <div id="save_output_btns">
            <p id="copy_save_note"></p>
            <button id="copy_save_done"></button>
        </div>
        <form>
            <textarea id="svg_source_textarea" spellcheck="false" rows="5" cols="80"></textarea>
        </form>
        <label class="tool_label" for="tool_source_dynamic">
          <input type="checkbox" id="tool_source_dynamic" checked>Toggle dynamic size
        </label>
    </div>
</elix-dialog>`,H=document.createElement(`template`);H.innerHTML=V;var U=class extends HTMLElement{constructor(){super(),this._shadowRoot=this.attachShadow({mode:`open`}),this._shadowRoot.append(H.content.cloneNode(!0)),this.$dialog=this._shadowRoot.querySelector(`#svg_source_editor`),this.$copyBtn=this._shadowRoot.querySelector(`#copy_save_done`),this.$saveBtn=this._shadowRoot.querySelector(`#tool_source_save`),this.$cancelBtn=this._shadowRoot.querySelector(`#tool_source_cancel`),this.$sourceTxt=this._shadowRoot.querySelector(`#svg_source_textarea`),this.$copySec=this._shadowRoot.querySelector(`#save_output_btns`),this.$applySec=this._shadowRoot.querySelector(`#tool_source_back`),this.$toggleDynamic=this._shadowRoot.querySelector(`#tool_source_dynamic`),this.$toggleDynamic.checked=svgEditor.configObj.curConfig.dynamicOutput}init(e){this.setAttribute(`tools-source_save`,e.t(`tools.source_save`)),this.setAttribute(`common-cancel`,e.t(`common.cancel`)),this.setAttribute(`notification-source_dialog_note`,e.t(`notification.source_dialog_note`)),this.setAttribute(`config-done`,e.t(`config.done`))}static get observedAttributes(){return[`dialog`,`value`,`applysec`,`copysec`,`tools-source_save`,`common-cancel`,`notification-source_dialog_note`,`config-done`]}attributeChangedCallback(e,t,n){if(t===n)return;let r;switch(e){case`dialog`:n===`open`?(this.$sourceTxt.focus(),this.$dialog.open()):(this.$dialog.close(),this.$sourceTxt.blur());break;case`applysec`:n===`false`?this.$applySec.style.display=`none`:this.$applySec.style.display=`block`;break;case`copysec`:n===`false`?this.$copySec.style.display=`none`:this.$copySec.style.display=`block`;break;case`value`:this.$sourceTxt.value=n;break;case`tools-source_save`:this.$saveBtn.textContent=n;break;case`common-cancel`:this.$cancelBtn.textContent=n;break;case`notification-source_dialog_note`:r=this._shadowRoot.querySelector(`#copy_save_note`),r.textContent=n;break;case`config-done`:this.$copyBtn.textContent=n;break;default:super.attributeChangedCallback(e,t,n)}}get dialog(){return this.getAttribute(`dialog`)}set dialog(e){this.setAttribute(`dialog`,e)}get value(){return this.getAttribute(`value`)}set value(e){this.setAttribute(`value`,e)}get applysec(){return this.getAttribute(`applysec`)}set applysec(e){this.setAttribute(`applysec`,e)}get copysec(){return this.getAttribute(`copysec`)}set copysec(e){this.setAttribute(`copysec`,e)}connectedCallback(){let e=()=>{let e=new CustomEvent(`change`,{detail:{dialog:`closed`}});this.dispatchEvent(e)};svgEditor.$click(this.$copyBtn,()=>{let e=new CustomEvent(`change`,{detail:{copy:`click`,value:this.$sourceTxt.value}});this.dispatchEvent(e)}),svgEditor.$click(this.$saveBtn,()=>{let e=new CustomEvent(`change`,{detail:{value:this.$sourceTxt.value,dialog:`close`}});this.dispatchEvent(e)}),svgEditor.$click(this.$cancelBtn,e),svgEditor.$click(this.$toggleDynamic,()=>{let e=new CustomEvent(`change`,{detail:{dynamic:this.$toggleDynamic.checked,dialog:`dynamic`}});this.dispatchEvent(e)}),this.$dialog.addEventListener(`close`,e)}};customElements.define(`se-svg-source-editor-dialog`,U);var W=`<style>
    .contextMenu {
        position: absolute;
        z-index: 99999;
        border: solid 1px rgba(0, 0, 0, .33);
        background: rgba(255, 255, 255, .95);
        padding: 5px 0;
        margin: 0px;
        display: none;
        font: 12px/15px Lucida Sans, Helvetica, Verdana, sans-serif;
        border-radius: 5px;
        -moz-border-radius: 5px;
        -moz-box-shadow: 2px 5px 10px rgba(0, 0, 0, .3);
        -webkit-box-shadow: 2px 5px 10px rgba(0, 0, 0, .3);
        box-shadow: 2px 5px 10px rgba(0, 0, 0, .3);
    }

    .contextMenu li {
        list-style: none;
        padding: 0px;
        margin: 0px;
    }

    .contextMenu .shortcut {
        width: 115px;
        text-align: right;
        float: right;
    }

    .contextMenu a {
        -moz-user-select: none;
        -webkit-user-select: none;
        user-select: none;
        color: #222;
        text-decoration: none;
        display: block;
        line-height: 20px;
        height: 20px;
        background-position: 6px center;
        background-repeat: no-repeat;
        outline: none;
        padding: 0px 15px 1px 20px;
    }

    .contextMenu li.hover a {
        background-color: #2e5dea;
        color: white;
        cursor: default;
    }

    .contextMenu li.disabled a {
        color: #999;
        pointer-events: none;
    }

    .contextMenu li.hover.disabled a {
        background-color: transparent;
    }

    .contextMenu li.separator {
        border-top: solid 1px #E3E3E3;
        padding-top: 5px;
        margin-top: 5px;
    }
</style>
<ul id="cmenu_canvas" class="contextMenu">
    <li>
        <a href="#cut" id="se-cut">
            <span class="shortcut">META+X</span>
        </a>
    </li>
    <li>
        <a href="#copy" id="se-copy">
            <span class="shortcut">META+C</span>
        </a>
    </li>
    <li>
        <a href="#paste" id="se-paste"></a>
    </li>
    <li>
        <a href="#paste_in_place" id="se-paste-in-place"></a>
    </li>
    <li class="separator">
        <a href="#delete" id="se-delete">
            <span class="shortcut">BACKSPACE</span>
        </a>
    </li>
    <li class="separator">
        <a href="#group" id="se-group">
            <span class="shortcut">G</span>
        </a>
    </li>
    <li>
        <a href="#ungroup" id="se-ungroup">
            <span class="shortcut">G</span>
        </a>
    </li>
    <li class="separator">
        <a href="#move_front" id="se-move-front">
            <span class="shortcut">CTRL+SHFT+]</span>
        </a>
    </li>
    <li>
        <a href="#move_up" id="se-move-up">
            <span class="shortcut">CTRL+]</span>
        </a>
    </li>
    <li>
        <a href="#move_down" id="se-move-down">
            <span class="shortcut">CTRL+[</span>
        </a>
    </li>
    <li>
        <a href="#move_back" id="se-move-back">
            <span class="shortcut">CTRL+SHFT+[</span>
        </a>
    </li>
</ul>`,G=document.createElement(`template`);G.innerHTML=W;var K=class extends HTMLElement{constructor(){super(),this._shadowRoot=this.attachShadow({mode:`open`}),this._shadowRoot.append(G.content.cloneNode(!0)),this._workarea=document.getElementById(`workarea`),this.$dialog=this._shadowRoot.querySelector(`#cmenu_canvas`),this.$copyLink=this._shadowRoot.querySelector(`#se-copy`),this.$cutLink=this._shadowRoot.querySelector(`#se-cut`),this.$pasteLink=this._shadowRoot.querySelector(`#se-paste`),this.$pasteInPlaceLink=this._shadowRoot.querySelector(`#se-paste-in-place`),this.$deleteLink=this._shadowRoot.querySelector(`#se-delete`),this.$groupLink=this._shadowRoot.querySelector(`#se-group`),this.$ungroupLink=this._shadowRoot.querySelector(`#se-ungroup`),this.$moveFrontLink=this._shadowRoot.querySelector(`#se-move-front`),this.$moveUpLink=this._shadowRoot.querySelector(`#se-move-up`),this.$moveDownLink=this._shadowRoot.querySelector(`#se-move-down`),this.$moveBackLink=this._shadowRoot.querySelector(`#se-move-back`)}init(e){this.setAttribute(`tools-cut`,e.t(`tools.cut`)),this.setAttribute(`tools-copy`,e.t(`tools.copy`)),this.setAttribute(`tools-paste`,e.t(`tools.paste`)),this.setAttribute(`tools-paste_in_place`,e.t(`tools.paste_in_place`)),this.setAttribute(`tools-delete`,e.t(`tools.delete`)),this.setAttribute(`tools-group`,e.t(`tools.group`)),this.setAttribute(`tools-ungroup`,e.t(`tools.ungroup`)),this.setAttribute(`tools-move_front`,e.t(`tools.move_front`)),this.setAttribute(`tools-move_up`,e.t(`tools.move_up`)),this.setAttribute(`tools-move_down`,e.t(`tools.move_down`)),this.setAttribute(`tools-move_back`,e.t(`tools.move_back`))}static get observedAttributes(){return[`disableallmenu`,`enablemenuitems`,`disablemenuitems`,`tools-cut`,`tools-copy`,`tools-paste`,`tools-paste_in_place`,`tools-delete`,`tools-group`,`tools-ungroup`,`tools-move_front`,`tools-move_up`,`tools-move_down`,`tools-move_back`]}attributeChangedCallback(e,t,n){let r=[],i,a=this._shadowRoot;switch(e){case`disableallmenu`:n===`true`&&a.querySelectorAll(`li`).forEach(function(e){e.classList.add(`disabled`)});break;case`enablemenuitems`:r=n.split(`,`),r.forEach(function(e){a.querySelector(`a[href*="`+e+`"]`).parentElement.classList.remove(`disabled`)});break;case`disablemenuitems`:r=n.split(`,`),r.forEach(function(e){a.querySelector(`a[href*="`+e+`"]`).parentElement.classList.add(`disabled`)});break;case`tools-cut`:i=document.createTextNode(n),this.$cutLink.prepend(i);break;case`tools-copy`:i=document.createTextNode(n),this.$copyLink.prepend(i);break;case`tools-paste`:this.$pasteLink.textContent=n;break;case`tools-paste_in_place`:this.$pasteInPlaceLink.textContent=n;break;case`tools-delete`:i=document.createTextNode(n),this.$deleteLink.prepend(i);break;case`tools-group`:i=document.createTextNode(n),this.$groupLink.prepend(i);break;case`tools-ungroup`:i=document.createTextNode(n),this.$ungroupLink.prepend(i);break;case`tools-move_front`:i=document.createTextNode(n),this.$moveFrontLink.prepend(i);break;case`tools-move_up`:i=document.createTextNode(n),this.$moveUpLink.prepend(i);break;case`tools-move_down`:i=document.createTextNode(n),this.$moveDownLink.prepend(i);break;case`tools-move_back`:i=document.createTextNode(n),this.$moveBackLink.prepend(i)}}get disableallmenu(){return this.getAttribute(`disableallmenu`)}set disableallmenu(e){this.setAttribute(`disableallmenu`,e)}get enablemenuitems(){return this.getAttribute(`enablemenuitems`)}set enablemenuitems(e){this.setAttribute(`enablemenuitems`,e)}get disablemenuitems(){return this.getAttribute(`disablemenuitems`)}set disablemenuitems(e){this.setAttribute(`disablemenuitems`,e)}connectedCallback(){let e=this,t=t=>{t.preventDefault();let n=t.pageX,r=t.pageY,i=screen.width-250,a=screen.height-426;n>i&&(n=i),r>a&&(r=a),e.$dialog.style.top=r+`px`,e.$dialog.style.left=n+`px`,e.$dialog.style.display=`block`},n=t=>{t.button!==2&&(e.$dialog.style.display=`none`)},r=(e,t)=>{let n=new CustomEvent(`change`,{detail:{trigger:t}});this.dispatchEvent(n)};this._workarea.addEventListener(`contextmenu`,t),this._workarea.addEventListener(`mousedown`,n),svgEditor.$click(this.$cutLink,e=>r(e,`cut`)),svgEditor.$click(this.$copyLink,e=>r(e,`copy`)),svgEditor.$click(this.$pasteLink,e=>r(e,`paste`)),svgEditor.$click(this.$pasteInPlaceLink,e=>r(e,`paste_in_place`)),svgEditor.$click(this.$deleteLink,e=>r(e,`delete`)),svgEditor.$click(this.$groupLink,e=>r(e,`group`)),svgEditor.$click(this.$ungroupLink,e=>r(e,`ungroup`)),svgEditor.$click(this.$moveFrontLink,e=>r(e,`move_front`)),svgEditor.$click(this.$moveUpLink,e=>r(e,`move_up`)),svgEditor.$click(this.$moveDownLink,e=>r(e,`move_down`)),svgEditor.$click(this.$moveBackLink,e=>r(e,`move_back`))}};customElements.define(`se-cmenu_canvas-dialog`,K);var q=`<style>
    .contextMenu {
        position: absolute;
        z-index: 99999;
        border: solid 1px rgba(0, 0, 0, .33);
        background: rgba(255, 255, 255, .95);
        padding: 5px 0;
        margin: 0px;
        display: none;
        font: 12px/15px Lucida Sans, Helvetica, Verdana, sans-serif;
        border-radius: 5px;
        -moz-border-radius: 5px;
        -moz-box-shadow: 2px 5px 10px rgba(0, 0, 0, .3);
        -webkit-box-shadow: 2px 5px 10px rgba(0, 0, 0, .3);
        box-shadow: 2px 5px 10px rgba(0, 0, 0, .3);
    }

    .contextMenu li {
        list-style: none;
        padding: 0px;
        margin: 0px;
    }

    .contextMenu .shortcut {
        width: 115px;
        text-align: right;
        float: right;
    }

    .contextMenu a {
        -moz-user-select: none;
        -webkit-user-select: none;
        user-select: none;
        color: #222;
        text-decoration: none;
        display: block;
        line-height: 20px;
        height: 20px;
        background-position: 6px center;
        background-repeat: no-repeat;
        outline: none;
        padding: 0px 15px 1px 20px;
    }

    .contextMenu li.hover a {
        background-color: #2e5dea;
        color: white;
        cursor: default;
    }

    .contextMenu li.disabled a {
        color: #999;
        pointer-events: none;
    }

    .contextMenu li.hover.disabled a {
        background-color: transparent;
    }

    .contextMenu li.separator {
        border-top: solid 1px #E3E3E3;
        padding-top: 5px;
        margin-top: 5px;
    }
</style>
<ul id="cmenu_layers" class="contextMenu">
    <li><a href="#dupe" id="se-dupe">#{svgEditor.i18next.t('layers.dupe')}</a></li>
    <li><a href="#delete" id="se-layer-delete">#{svgEditor.i18next.t('layers.del')}</a></li>
    <li><a href="#merge_down" id="se-merge-down">#{svgEditor.i18next.t('layers.merge_down')}</a></li>
    <li><a href="#merge_all" id="se-merge-all">#{svgEditor.i18next.t('layers.merge_all')}</a></li>
</ul>`,J=document.createElement(`template`);J.innerHTML=q;var Y=class extends HTMLElement{constructor(){super(),this._shadowRoot=this.attachShadow({mode:`open`}),this._shadowRoot.append(J.content.cloneNode(!0)),this.source=``,this._workarea=void 0,this.$sidePanels=document.getElementById(`sidepanels`),this.$dialog=this._shadowRoot.querySelector(`#cmenu_layers`),this.$duplicateLink=this._shadowRoot.querySelector(`#se-dupe`),this.$deleteLink=this._shadowRoot.querySelector(`#se-layer-delete`),this.$mergeDownLink=this._shadowRoot.querySelector(`#se-merge-down`),this.$mergeAllLink=this._shadowRoot.querySelector(`#se-merge-all`)}init(e){this.setAttribute(`layers-dupe`,e.t(`layers.dupe`)),this.setAttribute(`layers-del`,e.t(`layers.del`)),this.setAttribute(`layers-merge_down`,e.t(`layers.merge_down`)),this.setAttribute(`layers-merge_all`,e.t(`layers.merge_all`))}static get observedAttributes(){return[`value`,`leftclick`,`layers-dupe`,`layers-del`,`layers-merge_down`,`layers-merge_all`]}attributeChangedCallback(e,t,n){if(t!==n)switch(e){case`value`:this.source=n,n!==``&&n!==void 0&&(this._workarea=document.getElementById(this.source));break;case`layers-dupe`:this.$duplicateLink.textContent=n;break;case`layers-del`:this.$deleteLink.textContent=n;break;case`layers-merge_down`:this.$mergeDownLink.textContent=n;break;case`layers-merge_all`:this.$mergeAllLink.textContent=n}}get value(){return this.getAttribute(`value`)}set value(e){this.setAttribute(`value`,e)}get leftclick(){return this.getAttribute(`leftclick`)}set leftclick(e){this.setAttribute(`leftclick`,e)}connectedCallback(){let e=this,t=t=>{t.preventDefault(),e.$dialog.style.top=t.pageY+`px`,e.$dialog.style.left=t.pageX-126+`px`,e.$dialog.style.display=`block`},n=t=>{t.button!==2&&(e.$dialog.style.display=`none`)},r=(t,n,r)=>{let i=new CustomEvent(`change`,{detail:{trigger:n,source:r}});this.dispatchEvent(i),e.$dialog.style.display=`none`};this._workarea!==void 0&&(this._workarea.addEventListener(`contextmenu`,t),this.getAttribute(`leftclick`)===`true`&&svgEditor.$click(this._workarea,t),this._workarea.addEventListener(`mousedown`,n),this.$sidePanels.addEventListener(`mousedown`,n)),svgEditor.$click(this.$duplicateLink,e=>r(e,`dupe`,this.source)),svgEditor.$click(this.$deleteLink,e=>r(e,`delete`,this.source)),svgEditor.$click(this.$mergeDownLink,e=>r(e,`merge_down`,this.source)),svgEditor.$click(this.$mergeAllLink,e=>r(e,`merge_all`,this.source))}};customElements.define(`se-cmenu-layers`,Y);var X=class extends k{get choiceButtons(){return this[l].choiceButtons}get choiceButtonPartType(){return this[l].choiceButtonPartType}set choiceButtonPartType(e){this[c]({choiceButtonPartType:e})}get choices(){return this[l].choices}set choices(e){this[c]({choices:e})}get[n](){return Object.assign(super[n],{choiceButtonPartType:`button`,choiceButtons:[],choices:[`OK`]})}[i](e){let t=!1,n=e.key.length===1&&e.key.toLowerCase();if(n){let e=this.choices.find(e=>e[0].toLowerCase()===n);e&&(this.close({choice:e}),t=!0)}return t||super[i]&&super[i](e)||!1}[r](n){super[r](n),this[t]&&this[e].choiceButtonContainer.addEventListener(`click`,async e=>{let t=e.target;if(t instanceof HTMLElement){let e=t.textContent;this[o]=!0,await this.close({choice:e}),this[o]=!1}}),n.choiceButtons&&b(this[e].choiceButtonContainer,this[l].choiceButtons)}[a](e,t){let n=super[a](e,t);if(t.choiceButtonPartType||t.choices){let t=e.choices.map(t=>{let n=ee(e.choiceButtonPartType);return`part`in n&&(n.part=`choice-button`),n.textContent=t,n});Object.freeze(t),Object.assign(n,{choiceButtons:t})}return n}get[d](){let e=super[d],t=e.content.querySelector(`slot:not([name])`);return t&&t.replaceWith(_.html`
        <div id="alertDialogContent">
          <slot></slot>
          <div id="choiceButtonContainer" part="choice-button-container"></div>
        </div>
      `),e}},Z=class extends j(X){get[n](){return Object.assign(super[n],{choiceButtonPartType:g})}get[d](){let e=super[d];return e.content.append(_.html`
        <style>
          [part~="frame"] {
            padding: 1em;
          }

          [part~="choice-button-container"] {
            margin-top: 1em;
          }

          [part~="choice-button"]:not(:first-child) {
            margin-left: 0.5em;
          }
        </style>
      `),e}},Q=class extends Z{get[d](){let e=super[d],t=e.content.querySelector(`#frameContent`);return t&&t.replaceWith(_.html`
        <div id="alertDialogContent">
          <div id="se-content-alert">
            <slot></slot>
          </div>
          <div id="choiceButtonContainer" part="choice-button-container"></div>
        </div>
      `),e.content.append(_.html`
        <style>
          [part~="frame"] {
            padding: 1em;
            background: #CCC;
            width: 300px;
            border: 1px outset #777;
            font-size: 0.8em;
            font-family: Verdana,Helvetica,sans-serif;
            border-radius: 5px;
            -moz-border-radius: 5px;
            -webkit-border-radius: 5px;
          }

          [part~="choice-button-container"] {
            margin-top: 1em;
            text-align: center;
          }

          [part~="choice-button"]:not(:first-child) {
            margin-left: 0.5em;
          }
          #se-content-alert{
            height: 95px;
            background: #DDD;
            overflow: auto;
            text-align: left;
            border: 1px solid #5a6162;
            padding: 1em;
            border-radius: 5px;
            -moz-border-radius: 5px;
            -webkit-border-radius: 5px;
          }
        </style>
      `),e}keyChoice=null;get[i](){return e=>{e.key===`Escape`&&(this.keyChoice=`Cancel`,this.close())}}};customElements.define(`se-elix-alert-dialog`,Q),window.seSelect=async(e,t)=>{let n=new Q;return n.textContent=e,n.choices=t,n.open(),(await n.whenClosed()).choice},window.seConfirm=async(e,t)=>{let n=new Q;n.textContent=e,n.choices=t===void 0?[`Ok`,`Cancel`]:t,n.open();let r=await n.whenClosed();return n.keyChoice??r.choice};var ne=class extends HTMLElement{constructor(){super(),this._shadowRoot=this.attachShadow({mode:`open`}),this.dialog=new Q}static get observedAttributes(){return[`title`,`close`]}attributeChangedCallback(e,t,n){switch(e){case`title`:this.dialog.opened&&this.dialog.close(),this.dialog.textContent=n,this.dialog.choices=[`Cancel`],this.dialog.open();break;case`close`:this.dialog.opened?this.dialog.close():this.dialog.open();break;default:console.error(`unknown attr for:`,e,`newValue =`,n)}}get title(){return this.getAttribute(`title`)}set title(e){this.setAttribute(`title`,e)}get close(){return this.getAttribute(`close`)}set close(e){e?this.setAttribute(`close`,`true`):this.removeAttribute(`close`)}};customElements.define(`se-prompt-dialog`,ne),window.seAlert=e=>{let t=new Q;t.textContent=e,t.choices=[`Ok`],t.open()};var re=`<style>
    #dialog_content {
        margin: 10px 10px 5px 10px;
        background: #5a6162;
        overflow: auto;
        border: 1px solid #c8c8c8;
    }

    #dialog_content p,
    #dialog_content select,
    #dialog_content label {
        margin: 10px;
        line-height: 0.3em;
        color: #fff
    }

    #dialog_container {
        font-family: Verdana;
        text-align: center;
        left: 50%;
        top: 50%;
        max-width: 400px;
        z-index: 50001;
        background: #5a6162;
        border: 1px outset #777;
        font-family: Verdana, Helvetica, sans-serif;
        font-size: 0.8em;
    }

    #dialog_container,
    #dialog_content {
        border-radius: 5px;
        -moz-border-radius: 5px;
        -webkit-border-radius: 5px;
    }

    #dialog_buttons input[type=text] {
        width: 90%;
        display: block;
        margin: 0 0 5px 11px;
    }

    #dialog_buttons input[type=button] {
        margin: 0 1em;
    }

    .se-select {
        text-align: center;
    }

    elix-number-spin-box {
        margin-left: 15px;
    }
</style>
<elix-dialog id="export_box" aria-label="export svg" closed>
    <div class="overlay"></div>
    <div id="dialog_container">
        <div id="dialog_content">
            <p id="export_select"></p>
            <se-select id="se-storage-pref" label="" options="PNG,JPEG,BMP,WEBP,PDF" values="PNG::JPEG::BMP::WEBP::PDF"></se-select>
            <se-spin-input id="se-quality" label="ui.quality" size="3" min="0" max="100" value="100" step="5" />
        </div>
        <div id="dialog_buttons">
            <button id="export_ok"></button>
            <button id="export_cancel"></button>
        </div>
    </div>
</elix-dialog>`,$=document.createElement(`template`);$.innerHTML=re;var ie=class extends HTMLElement{constructor(){super(),this._shadowRoot=this.attachShadow({mode:`open`}),this._shadowRoot.append($.content.cloneNode(!0)),this.$dialog=this._shadowRoot.querySelector(`#export_box`),this.$okBtn=this._shadowRoot.querySelector(`#export_ok`),this.$cancelBtn=this._shadowRoot.querySelector(`#export_cancel`),this.$exportOption=this._shadowRoot.querySelector(`#se-storage-pref`),this.$qualityCont=this._shadowRoot.querySelector(`#se-quality`),this.$input=this._shadowRoot.querySelector(`#se-quality`),this.value=1}init(e){this.setAttribute(`common-ok`,e.t(`common.ok`)),this.setAttribute(`common-cancel`,e.t(`common.cancel`)),this.setAttribute(`ui-export_type_label`,e.t(`ui.export_type_label`)),this.value=100}static get observedAttributes(){return[`dialog`,`common-ok`,`common-cancel`,`ui-export_type_label`]}attributeChangedCallback(e,t,n){let r;switch(e){case`dialog`:n===`open`?this.$dialog.open():this.$dialog.close();break;case`common-ok`:this.$okBtn.textContent=n;break;case`common-cancel`:this.$cancelBtn.textContent=n;break;case`ui-export_type_label`:r=this._shadowRoot.querySelector(`#export_select`),r.textContent=n}}get dialog(){return this.getAttribute(`dialog`)}set dialog(e){this.setAttribute(`dialog`,e)}connectedCallback(){this.$input.addEventListener(`change`,e=>{e.preventDefault(),this.value=e.target.value}),svgEditor.$click(this.$input,e=>{e.preventDefault(),this.value=e.target.value});let e=(e,t)=>{if(t===`cancel`)document.getElementById(`se-export-dialog`).setAttribute(`dialog`,`close`);else{let e=new CustomEvent(`change`,{detail:{trigger:t,imgType:this.$exportOption.value,quality:this.value}});this.dispatchEvent(e),document.getElementById(`se-export-dialog`).setAttribute(`dialog`,`close`)}},t=e=>{e.target.value===`PDF`?this.$qualityCont.style.display=`none`:this.$qualityCont.style.display=`block`};svgEditor.$click(this.$okBtn,t=>e(t,`ok`)),svgEditor.$click(this.$cancelBtn,t=>e(t,`cancel`)),this.$exportOption.addEventListener(`change`,e=>t(e))}};customElements.define(`se-export-dialog`,ie);