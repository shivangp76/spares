var e=`<style>
    #dialog_content {
        margin: 10px 10px 5px 10px;
        background: #DDD;
        overflow: auto;
        text-align: left;
        border: 1px solid #5a6162;
    }

    #dialog_content p,
    #dialog_content select,
    #dialog_content label {
        margin: 10px;
        line-height: 1.3em;
    }

    #dialog_container {
        font-family: Verdana;
        text-align: center;
        left: 50%;
        top: 50%;
        max-width: 440px;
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
</style>
<elix-dialog id="dialog_box" aria-label="SVG-Edit storage preferences" closed>
    <div class="overlay"></div>
    <div id="dialog_container">
        <div id="dialog_content">
            <p id="notificationNote"> </p>
            <select id="se-storage-pref">
                <option value="prefsAndContent" id="prefsAndContent"></option>
                <option value="prefsOnly" id="prefsOnly"></option>
                <option value="noPrefsOrContent" id="noPrefsOrContent"></option>
            </select>
            <label title="" id="se-remember-title">
                <input type="checkbox" id="se-remember" value="" checked>
            </label>
        </div>
        <div id="dialog_buttons">
            <button id="storage_ok"></button>
            <button id="storage_cancel"></button>
        </div>
    </div>
</elix-dialog>`,t=document.createElement(`template`);t.innerHTML=e;var n=class extends HTMLElement{constructor(){super(),this._shadowRoot=this.attachShadow({mode:`open`}),this._shadowRoot.append(t.content.cloneNode(!0)),this.$dialog=this._shadowRoot.querySelector(`#dialog_box`),this.$storage=this._shadowRoot.querySelector(`#js-storage`),this.$okBtn=this._shadowRoot.querySelector(`#storage_ok`),this.$cancelBtn=this._shadowRoot.querySelector(`#storage_cancel`),this.$storageInput=this._shadowRoot.querySelector(`#se-storage-pref`),this.$rememberInput=this._shadowRoot.querySelector(`#se-remember`)}init(e){this.setAttribute(`common-ok`,e.t(`common.ok`)),this.setAttribute(`common-cancel`,e.t(`common.cancel`)),this.setAttribute(`notify-editor_pref_msg`,e.t(`notification.editorPreferencesMsg`)),this.setAttribute(`properties-prefs_and_content`,e.t(`properties.prefs_and_content`)),this.setAttribute(`properties-prefs_only`,e.t(`properties.prefs_only`)),this.setAttribute(`properties-no_prefs_or_content`,e.t(`properties.no_prefs_or_content`)),this.setAttribute(`tools-remember_this_choice`,e.t(`tools.remember_this_choice`)),this.setAttribute(`tools-remember_this_choice_title`,e.t(`tools.remember_this_choice_title`))}static get observedAttributes(){return[`dialog`,`storage`,`common-ok`,`common-cancel`,`notify-editor_pref_msg`,`properties-prefs_and_content`,`tools-remember_this_choice`,`tools-remember_this_choice_title`,`properties-prefs_only`,`properties-no_prefs_or_content`]}attributeChangedCallback(e,t,n){let r;switch(e){case`dialog`:n===`open`?this.$dialog.open():this.$dialog.close();break;case`storage`:n===`true`?this.$storageInput.options[0].disabled=!1:this.$storageInput.options[0].disabled=!0;break;case`common-ok`:this.$okBtn.textContent=n;break;case`common-cancel`:this.$cancelBtn.textContent=n;break;case`notify-editor_pref_msg`:r=this._shadowRoot.querySelector(`#notificationNote`),r.textContent=n;break;case`properties-prefs_and_content`:r=this._shadowRoot.querySelector(`#prefsAndContent`),r.textContent=n;break;case`properties-prefs_only`:r=this._shadowRoot.querySelector(`#prefsOnly`),r.textContent=n;break;case`properties-no_prefs_or_content`:r=this._shadowRoot.querySelector(`#noPrefsOrContent`),r.textContent=n;break;case`tools-remember_this_choice`:r=this._shadowRoot.querySelector(`#se-remember-title`),r.prepend(n);break;case`tools-remember_this_choice_title`:r=this._shadowRoot.querySelector(`#se-remember-title`),r.setAttribute(`title`,n)}}get dialog(){return this.getAttribute(`dialog`)}set dialog(e){this.setAttribute(`dialog`,e)}connectedCallback(){let e=(e,t)=>{let n=new CustomEvent(`change`,{detail:{trigger:t,select:this.$storageInput.value,checkbox:this.$rememberInput.checked}});this.dispatchEvent(n)};svgEditor.$click(this.$okBtn,t=>e(t,`ok`)),svgEditor.$click(this.$cancelBtn,t=>e(t,`cancel`))}};customElements.define(`se-storage-dialog`,n);export{n as t};