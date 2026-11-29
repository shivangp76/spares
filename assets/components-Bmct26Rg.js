import{t as e}from"./preload-helper-DRUhR131.js";import{t}from"./_rolldown_dynamic_import_helper-CIAwlR2T.js";import{$ as n,A as r,B as i,C as a,D as o,E as s,F as c,G as l,H as u,I as d,J as f,K as p,L as m,M as h,N as g,O as _,P as v,Q as y,R as b,S as x,T as S,U as C,V as w,W as T,X as E,Y as D,Z as O,_ as ee,a as te,b as ne,c as re,d as ie,et as k,g as ae,h as oe,i as se,it as ce,j as A,k as j,l as le,m as M,n as ue,nt as de,o as N,p as P,q as F,r as I,rt as L,s as fe,t as R,tt as z,u as B,v as V,x as H,z as U}from"./svgcanvas-DNwYa02L.js";var W=e=>typeof e==`string`,G=()=>{let e,t,n=new Promise((n,r)=>{e=n,t=r});return n.resolve=e,n.reject=t,n},pe=e=>e==null?``:String(e),me=(e,t,n)=>{e.forEach(e=>{t[e]&&(n[e]=t[e])})},he=/###/g,ge=e=>e&&e.includes(`###`)?e.replace(he,`.`):e,K=e=>!e||W(e),_e=(e,t,n)=>{let r=W(t)?t.split(`.`):t,i=0;for(;i<r.length-1;){if(K(e))return{};let t=ge(r[i]);!e[t]&&n&&(e[t]=new n),e=Object.prototype.hasOwnProperty.call(e,t)?e[t]:{},++i}return K(e)?{}:{obj:e,k:ge(r[i])}},ve=(e,t,n)=>{let{obj:r,k:i}=_e(e,t,Object);if(r!==void 0||t.length===1){r[i]=n;return}let a=t[t.length-1],o=t.slice(0,t.length-1),s=_e(e,o,Object);for(;s.obj===void 0&&o.length;)a=`${o[o.length-1]}.${a}`,o=o.slice(0,o.length-1),s=_e(e,o,Object),s?.obj&&s.obj[`${s.k}.${a}`]!==void 0&&(s.obj=void 0);s.obj[`${s.k}.${a}`]=n},q=(e,t,n,r)=>{let{obj:i,k:a}=_e(e,t,Object);i[a]=i[a]||[],i[a].push(n)},ye=(e,t)=>{let{obj:n,k:r}=_e(e,t);if(n&&Object.prototype.hasOwnProperty.call(n,r))return n[r]},be=(e,t,n)=>{let r=ye(e,n);return r===void 0?ye(t,n):r},xe=(e,t,n)=>{for(let r in t)r!==`__proto__`&&r!==`constructor`&&(Object.prototype.hasOwnProperty.call(e,r)?W(e[r])||e[r]instanceof String||W(t[r])||t[r]instanceof String?n&&(e[r]=t[r]):xe(e[r],t[r],n):e[r]=t[r]);return e},Se=e=>e.replace(/[\-\[\]\/\{\}\(\)\*\+\?\.\\\^\$\|]/g,`\\$&`),Ce={"&":`&amp;`,"<":`&lt;`,">":`&gt;`,'"':`&quot;`,"'":`&#39;`,"/":`&#x2F;`},we=e=>W(e)?e.replace(/[&<>"'\/]/g,e=>Ce[e]):e,Te=class{constructor(e){this.capacity=e,this.regExpMap=new Map,this.regExpQueue=[]}getRegExp(e){let t=this.regExpMap.get(e);if(t!==void 0)return t;let n=new RegExp(e);return this.regExpQueue.length===this.capacity&&this.regExpMap.delete(this.regExpQueue.shift()),this.regExpMap.set(e,n),this.regExpQueue.push(e),n}},Ee=[` `,`,`,`?`,`!`,`;`],De=new Te(20),Oe=(e,t,n)=>{t||=``,n||=``;let r=Ee.filter(e=>!t.includes(e)&&!n.includes(e));if(r.length===0)return!0;let i=De.getRegExp(`(${r.map(e=>e===`?`?`\\?`:e).join(`|`)})`),a=!i.test(e);if(!a){let t=e.indexOf(n);t>0&&!i.test(e.substring(0,t))&&(a=!0)}return a},ke=(e,t,n=`.`)=>{if(!e)return;if(e[t])return Object.prototype.hasOwnProperty.call(e,t)?e[t]:void 0;let r=t.split(n),i=e;for(let e=0;e<r.length;){if(!i||typeof i!=`object`)return;let t,a=``;for(let o=e;o<r.length;++o)if(o!==e&&(a+=n),a+=r[o],t=i[a],t!==void 0){if([`string`,`number`,`boolean`].includes(typeof t)&&o<r.length-1)continue;e+=o-e+1;break}i=t}return i},Ae=e=>e?.replace(/_/g,`-`),je={type:`logger`,log(e){this.output(`log`,e)},warn(e){this.output(`warn`,e)},error(e){this.output(`error`,e)},output(e,t){console?.[e]?.apply?.(console,t)}},J=new class e{constructor(e,t={}){this.init(e,t)}init(e,t={}){this.prefix=t.prefix||`i18next:`,this.logger=e||je,this.options=t,this.debug=t.debug}log(...e){return this.forward(e,`log`,``,!0)}warn(...e){return this.forward(e,`warn`,``,!0)}error(...e){return this.forward(e,`error`,``)}deprecate(...e){return this.forward(e,`warn`,`WARNING DEPRECATED: `,!0)}forward(e,t,n,r){return r&&!this.debug?null:(e=e.map(e=>W(e)?e.replace(/[\r\n\x00-\x1F\x7F]/g,` `):e),W(e[0])&&(e[0]=`${n}${this.prefix} ${e[0]}`),this.logger[t](e))}create(t){return new e(this.logger,{prefix:`${this.prefix}:${t}:`,...this.options})}clone(t){return t||=this.options,t.prefix=t.prefix||this.prefix,new e(this.logger,t)}},Me=class{constructor(){this.observers={}}on(e,t){return e.split(` `).forEach(e=>{this.observers[e]||(this.observers[e]=new Map);let n=this.observers[e].get(t)||0;this.observers[e].set(t,n+1)}),this}off(e,t){this.observers[e]&&(t?this.observers[e].delete(t):delete this.observers[e])}once(e,t){let n=(...r)=>{t(...r),this.off(e,n)};return this.on(e,n),this}emit(e,...t){this.observers[e]&&Array.from(this.observers[e].entries()).forEach(([e,n])=>{for(let r=0;r<n;r++)e(...t)}),this.observers[`*`]&&Array.from(this.observers[`*`].entries()).forEach(([n,r])=>{for(let i=0;i<r;i++)n(e,...t)})}},Ne=class extends Me{constructor(e,t={ns:[`translation`],defaultNS:`translation`}){super(),this.data=e||{},this.options=t,this.options.keySeparator===void 0&&(this.options.keySeparator=`.`),this.options.ignoreJSONStructure===void 0&&(this.options.ignoreJSONStructure=!0)}addNamespaces(e){this.options.ns.includes(e)||this.options.ns.push(e)}removeNamespaces(e){let t=this.options.ns.indexOf(e);t>-1&&this.options.ns.splice(t,1)}getResource(e,t,n,r={}){let i=r.keySeparator===void 0?this.options.keySeparator:r.keySeparator,a=r.ignoreJSONStructure===void 0?this.options.ignoreJSONStructure:r.ignoreJSONStructure,o;e.includes(`.`)?o=e.split(`.`):(o=[e,t],n&&(Array.isArray(n)?o.push(...n):W(n)&&i?o.push(...n.split(i)):o.push(n)));let s=ye(this.data,o);return!s&&!t&&!n&&e.includes(`.`)&&(e=o[0],t=o[1],n=o.slice(2).join(`.`)),s||!a||!W(n)?s:ke(this.data?.[e]?.[t],n,i)}addResource(e,t,n,r,i={silent:!1}){let a=i.keySeparator===void 0?this.options.keySeparator:i.keySeparator,o=[e,t];n&&(o=o.concat(a?n.split(a):n)),e.includes(`.`)&&(o=e.split(`.`),r=t,t=o[1]),this.addNamespaces(t),ve(this.data,o,r),i.silent||this.emit(`added`,e,t,n,r)}addResources(e,t,n,r={silent:!1}){for(let r in n)(W(n[r])||Array.isArray(n[r]))&&this.addResource(e,t,r,n[r],{silent:!0});r.silent||this.emit(`added`,e,t,n)}addResourceBundle(e,t,n,r,i,a={silent:!1,skipCopy:!1}){let o=[e,t];e.includes(`.`)&&(o=e.split(`.`),r=n,n=t,t=o[1]),this.addNamespaces(t);let s=ye(this.data,o)||{};a.skipCopy||(n=JSON.parse(JSON.stringify(n))),r?xe(s,n,i):s={...s,...n},ve(this.data,o,s),a.silent||this.emit(`added`,e,t,n)}removeResourceBundle(e,t){this.hasResourceBundle(e,t)&&delete this.data[e][t],this.removeNamespaces(t),this.emit(`removed`,e,t)}hasResourceBundle(e,t){return this.getResource(e,t)!==void 0}getResourceBundle(e,t){return t||=this.options.defaultNS,this.getResource(e,t)}getDataByLanguage(e){return this.data[e]}hasLanguageSomeTranslations(e){let t=this.getDataByLanguage(e);return!!(t&&Object.keys(t)||[]).find(e=>t[e]&&Object.keys(t[e]).length>0)}toJSON(){return this.data}},Pe={processors:{},addPostProcessor(e){this.processors[e.name]=e},handle(e,t,n,r,i){return e.forEach(e=>{t=this.processors[e]?.process(t,n,r,i)??t}),t}},Fe=Symbol(`i18next/PATH_KEY`);function Ie(){let e=[],t=Object.create(null),n;return t.get=(r,i)=>(n?.revoke?.(),i===Fe?e:(e.push(i),n=Proxy.revocable(r,t),n.proxy)),Proxy.revocable(Object.create(null),t).proxy}function Le(e,t){let{[Fe]:n}=e(Ie()),r=t?.keySeparator??`.`,i=t?.nsSeparator??`:`,a=t?.enableSelector===`strict`;if(n.length>1&&i){let e=t?.ns,o=a?Array.isArray(e)?e:e?[e]:null:Array.isArray(e)?e:null;if(o&&(a?o:o.length>1?o.slice(1):[]).includes(n[0]))return`${n[0]}${i}${n.slice(1).join(r)}`}return n.join(r)}var Re=e=>!W(e)&&typeof e!=`boolean`&&typeof e!=`number`,ze=class e extends Me{constructor(e,t={}){super(),me([`resourceStore`,`languageUtils`,`pluralResolver`,`interpolator`,`backendConnector`,`i18nFormat`,`utils`],e,this),this.options=t,this.options.keySeparator===void 0&&(this.options.keySeparator=`.`),this.logger=J.create(`translator`),this.checkedLoadedFor={}}changeLanguage(e){e&&(this.language=e)}exists(e,t={interpolation:{}}){let n={...t};if(e==null)return!1;let r=this.resolve(e,n);if(r?.res===void 0)return!1;let i=Re(r.res);return!(n.returnObjects===!1&&i)}extractFromKey(e,t){let n=t.nsSeparator===void 0?this.options.nsSeparator:t.nsSeparator;n===void 0&&(n=`:`);let r=t.keySeparator===void 0?this.options.keySeparator:t.keySeparator,i=t.ns||this.options.defaultNS||[],a=n&&e.includes(n),o=!this.options.userDefinedKeySeparator&&!t.keySeparator&&!this.options.userDefinedNsSeparator&&!t.nsSeparator&&!Oe(e,n,r);if(a&&!o){let t=e.match(this.interpolator.nestingRegexp);if(t&&t.length>0)return{key:e,namespaces:W(i)?[i]:i};let a=e.split(n);(n!==r||n===r&&this.options.ns.includes(a[0]))&&(i=a.shift()),e=a.join(r)}return{key:e,namespaces:W(i)?[i]:i}}translate(t,n,r){let i=typeof n==`object`?{...n}:n;if(typeof i!=`object`&&this.options.overloadTranslationOptionHandler&&(i=this.options.overloadTranslationOptionHandler(arguments)),typeof i==`object`&&(i={...i}),i||={},t==null)return``;typeof t==`function`&&(t=Le(t,{...this.options,...i})),Array.isArray(t)||(t=[String(t)]),t=t.map(e=>typeof e==`function`?Le(e,{...this.options,...i}):String(e));let a=i.returnDetails===void 0?this.options.returnDetails:i.returnDetails,o=i.keySeparator===void 0?this.options.keySeparator:i.keySeparator,{key:s,namespaces:c}=this.extractFromKey(t[t.length-1],i),l=c[c.length-1],u=i.nsSeparator===void 0?this.options.nsSeparator:i.nsSeparator;u===void 0&&(u=`:`);let d=i.lng||this.language,f=i.appendNamespaceToCIMode||this.options.appendNamespaceToCIMode;if(d?.toLowerCase()===`cimode`)return f?a?{res:`${l}${u}${s}`,usedKey:s,exactUsedKey:s,usedLng:d,usedNS:l,usedParams:this.getUsedParamsDetails(i)}:`${l}${u}${s}`:a?{res:s,usedKey:s,exactUsedKey:s,usedLng:d,usedNS:l,usedParams:this.getUsedParamsDetails(i)}:s;let p=this.resolve(t,i),m=p?.res,h=p?.usedKey||s,g=p?.exactUsedKey||s,_=[`[object Number]`,`[object Function]`,`[object RegExp]`],v=i.joinArrays===void 0?this.options.joinArrays:i.joinArrays,y=!this.i18nFormat||this.i18nFormat.handleAsObject,b=i.count!==void 0&&!W(i.count),x=e.hasDefaultValue(i),S=b?this.pluralResolver.getSuffix(d,i.count,i):``,C=i.ordinal&&b?this.pluralResolver.getSuffix(d,i.count,{ordinal:!1}):``,w=b&&!i.ordinal&&i.count===0,T=w&&i[`defaultValue${this.options.pluralSeparator}zero`]||i[`defaultValue${S}`]||i[`defaultValue${C}`]||i.defaultValue,E=m;y&&!m&&x&&(E=T);let D=Re(E),O=Object.prototype.toString.apply(E);if(y&&E&&D&&!_.includes(O)&&!(W(v)&&Array.isArray(E))){if(!i.returnObjects&&!this.options.returnObjects){this.options.returnedObjectHandler||this.logger.warn(`accessing an object - but returnObjects options is not enabled!`);let e=this.options.returnedObjectHandler?this.options.returnedObjectHandler(h,E,{...i,ns:c}):`key '${s} (${this.language})' returned an object instead of string.`;return a?(p.res=e,p.usedParams=this.getUsedParamsDetails(i),p):e}if(o){let e=Array.isArray(E),t=e?[]:{},n=e?g:h;for(let e in E)if(Object.prototype.hasOwnProperty.call(E,e)){let r=`${n}${o}${e}`;t[e]=x&&!m?this.translate(r,{...i,defaultValue:Re(T)?T[e]:void 0,joinArrays:!1,ns:c}):this.translate(r,{...i,joinArrays:!1,ns:c}),t[e]===r&&(t[e]=E[e])}m=t}}else if(y&&W(v)&&Array.isArray(m))m=m.join(v),m&&=this.extendTranslation(m,t,i,r);else{let e=!1,n=!1;!this.isValidLookup(m)&&x&&(e=!0,m=T),this.isValidLookup(m)||(n=!0,m=s);let a=(i.missingKeyNoValueFallbackToKey||this.options.missingKeyNoValueFallbackToKey)&&n?void 0:m,c=x&&T!==m&&this.options.updateMissing;if(n||e||c){if(this.logger.log(c?`updateKey`:`missingKey`,d,l,b&&!c?`${s}${this.pluralResolver.getSuffix(d,i.count,i)}`:s,c?T:m),o){let e=this.resolve(s,{...i,keySeparator:!1});e&&e.res&&this.logger.warn(`Seems the loaded translations were in flat JSON format instead of nested. Either set keySeparator: false on init or make sure your translations are published in nested format.`)}let e=[],t=this.languageUtils.getFallbackCodes(this.options.fallbackLng,i.lng||this.language);if(this.options.saveMissingTo===`fallback`&&t&&t[0])for(let n=0;n<t.length;n++)e.push(t[n]);else this.options.saveMissingTo===`all`?e=this.languageUtils.toResolveHierarchy(i.lng||this.language):e.push(i.lng||this.language);let n=(e,t,n)=>{let r=x&&n!==m?n:a;this.options.missingKeyHandler?this.options.missingKeyHandler(e,l,t,r,c,i):this.backendConnector?.saveMissing&&this.backendConnector.saveMissing(e,l,t,r,c,i),this.emit(`missingKey`,e,l,t,m)};this.options.saveMissing&&(this.options.saveMissingPlurals&&b?e.forEach(e=>{let t=this.pluralResolver.getSuffixes(e,i);w&&i[`defaultValue${this.options.pluralSeparator}zero`]&&!t.includes(`${this.options.pluralSeparator}zero`)&&t.push(`${this.options.pluralSeparator}zero`),t.forEach(t=>{n([e],s+t,i[`defaultValue${t}`]||T)})}):n(e,s,T))}m=this.extendTranslation(m,t,i,p,r),n&&m===s&&this.options.appendNamespaceToMissingKey&&(m=`${l}${u}${s}`),(n||e)&&this.options.parseMissingKeyHandler&&(m=this.options.parseMissingKeyHandler(this.options.appendNamespaceToMissingKey?`${l}${u}${s}`:s,e?m:void 0,i))}return a?(p.res=m,p.usedParams=this.getUsedParamsDetails(i),p):m}extendTranslation(e,t,n,r,i){if(this.i18nFormat?.parse)e=this.i18nFormat.parse(e,{...this.options.interpolation.defaultVariables,...n},n.lng||this.language||r.usedLng,r.usedNS,r.usedKey,{resolved:r});else if(!n.skipInterpolation){n.interpolation&&this.interpolator.init({...n,interpolation:{...this.options.interpolation,...n.interpolation}});let a=W(e)&&(n?.interpolation?.skipOnVariables===void 0?this.options.interpolation.skipOnVariables:n.interpolation.skipOnVariables),o;if(a){let t=e.match(this.interpolator.nestingRegexp);o=t&&t.length}let s=n.replace&&!W(n.replace)?n.replace:n;if(this.options.interpolation.defaultVariables&&(s={...this.options.interpolation.defaultVariables,...s}),e=this.interpolator.interpolate(e,s,n.lng||this.language||r.usedLng,n),a){let t=e.match(this.interpolator.nestingRegexp),r=t&&t.length;o<r&&(n.nest=!1)}!n.lng&&r&&r.res&&(n.lng=this.language||r.usedLng),n.nest!==!1&&(e=this.interpolator.nest(e,(...e)=>i?.[0]===e[0]&&!n.context?(this.logger.warn(`It seems you are nesting recursively key: ${e[0]} in key: ${t[0]}`),null):this.translate(...e,t),n)),n.interpolation&&this.interpolator.reset()}let a=n.postProcess||this.options.postProcess,o=W(a)?[a]:a;return e!=null&&o?.length&&n.applyPostProcessor!==!1&&(e=Pe.handle(o,e,t,this.options&&this.options.postProcessPassResolved?{i18nResolved:{...r,usedParams:this.getUsedParamsDetails(n)},...n}:n,this)),e}resolve(e,t={}){let n,r,i,a,o;return W(e)&&(e=[e]),Array.isArray(e)&&(e=e.map(e=>typeof e==`function`?Le(e,{...this.options,...t}):e)),e.forEach(e=>{if(this.isValidLookup(n))return;let s=this.extractFromKey(e,t),c=s.key;r=c;let l=s.namespaces;this.options.fallbackNS&&(l=l.concat(this.options.fallbackNS));let u=t.count!==void 0&&!W(t.count),d=u&&!t.ordinal&&t.count===0,f=t.context!==void 0&&(W(t.context)||typeof t.context==`number`)&&t.context!==``,p=t.lngs?t.lngs:this.languageUtils.toResolveHierarchy(t.lng||this.language,t.fallbackLng);l.forEach(e=>{this.isValidLookup(n)||(o=e,!this.checkedLoadedFor[`${p[0]}-${e}`]&&this.utils?.hasLoadedNamespace&&!this.utils?.hasLoadedNamespace(o)&&(this.checkedLoadedFor[`${p[0]}-${e}`]=!0,this.logger.warn(`key "${r}" for languages "${p.join(`, `)}" won't get resolved as namespace "${o}" was not yet loaded`,`This means something IS WRONG in your setup. You access the t function before i18next.init / i18next.loadNamespace / i18next.changeLanguage was done. Wait for the callback or Promise to resolve before accessing it!!!`)),p.forEach(r=>{if(this.isValidLookup(n))return;a=r;let o=[c];if(this.i18nFormat?.addLookupKeys)this.i18nFormat.addLookupKeys(o,c,r,e,t);else{let e;u&&(e=this.pluralResolver.getSuffix(r,t.count,t));let n=`${this.options.pluralSeparator}zero`,i=`${this.options.pluralSeparator}ordinal${this.options.pluralSeparator}`;if(u&&(t.ordinal&&e.startsWith(i)&&o.push(c+e.replace(i,this.options.pluralSeparator)),o.push(c+e),d&&o.push(c+n)),f){let r=`${c}${this.options.contextSeparator||`_`}${t.context}`;o.push(r),u&&(t.ordinal&&e.startsWith(i)&&o.push(r+e.replace(i,this.options.pluralSeparator)),o.push(r+e),d&&o.push(r+n))}}let s;for(;s=o.pop();)this.isValidLookup(n)||(i=s,n=this.getResource(r,e,s,t))}))})}),{res:n,usedKey:r,exactUsedKey:i,usedLng:a,usedNS:o}}isValidLookup(e){return e!==void 0&&!(!this.options.returnNull&&e===null)&&!(!this.options.returnEmptyString&&e===``)}getResource(e,t,n,r={}){return this.i18nFormat?.getResource?this.i18nFormat.getResource(e,t,n,r):this.resourceStore.getResource(e,t,n,r)}getUsedParamsDetails(e={}){let t=[`defaultValue`,`ordinal`,`context`,`replace`,`lng`,`lngs`,`fallbackLng`,`ns`,`keySeparator`,`nsSeparator`,`returnObjects`,`returnDetails`,`joinArrays`,`postProcess`,`interpolation`],n=e.replace&&!W(e.replace),r=n?e.replace:e;if(n&&e.count!==void 0&&(r={...r,count:e.count}),this.options.interpolation.defaultVariables&&(r={...this.options.interpolation.defaultVariables,...r}),!n){r={...r};for(let e of t)delete r[e]}return r}static hasDefaultValue(e){for(let t in e)if(Object.prototype.hasOwnProperty.call(e,t)&&t.startsWith(`defaultValue`)&&e[t]!==void 0)return!0;return!1}},Be=class{constructor(e){this.options=e,this.supportedLngs=this.options.supportedLngs||!1,this.logger=J.create(`languageUtils`)}getScriptPartFromCode(e){if(e=Ae(e),!e||!e.includes(`-`))return null;let t=e.split(`-`);return t.length===2||(t.pop(),t[t.length-1].toLowerCase()===`x`)?null:this.formatLanguageCode(t.join(`-`))}getLanguagePartFromCode(e){if(e=Ae(e),!e||!e.includes(`-`))return e;let t=e.split(`-`);return this.formatLanguageCode(t[0])}formatLanguageCode(e){if(W(e)&&e.includes(`-`)){let t;try{t=Intl.getCanonicalLocales(e)[0]}catch{}return t&&this.options.lowerCaseLng&&(t=t.toLowerCase()),t||(this.options.lowerCaseLng?e.toLowerCase():e)}return this.options.cleanCode||this.options.lowerCaseLng?e.toLowerCase():e}isSupportedCode(e){return(this.options.load===`languageOnly`||this.options.nonExplicitSupportedLngs)&&(e=this.getLanguagePartFromCode(e)),!this.supportedLngs||!this.supportedLngs.length||this.supportedLngs.includes(e)}getBestMatchFromCodes(e){if(!e)return null;let t;return e.forEach(e=>{if(t)return;let n=this.formatLanguageCode(e);(!this.options.supportedLngs||this.isSupportedCode(n))&&(t=n)}),!t&&this.options.supportedLngs&&e.forEach(e=>{if(t)return;let n=this.getScriptPartFromCode(e);if(this.isSupportedCode(n))return t=n;let r=this.getLanguagePartFromCode(e);if(this.isSupportedCode(r))return t=r;t=this.options.supportedLngs.find(e=>e===r?!0:!e.includes(`-`)&&!r.includes(`-`)?!1:!!(e.includes(`-`)&&!r.includes(`-`)&&e.slice(0,e.indexOf(`-`))===r||e.startsWith(r)&&r.length>1))}),t||=this.getFallbackCodes(this.options.fallbackLng)[0],t}getFallbackCodes(e,t){if(!e)return[];if(typeof e==`function`&&(e=e(t)),W(e)&&(e=[e]),Array.isArray(e))return e;if(!t)return e.default||[];let n=e[t];return n||=e[this.getScriptPartFromCode(t)],n||=e[this.formatLanguageCode(t)],n||=e[this.getLanguagePartFromCode(t)],n||=e.default,n||[]}toResolveHierarchy(e,t){let n=this.getFallbackCodes((t===!1?[]:t)||this.options.fallbackLng||[],e),r=[],i=e=>{e&&(this.isSupportedCode(e)?r.push(e):this.logger.warn(`rejecting language code not found in supportedLngs: ${e}`))};return W(e)&&(e.includes(`-`)||e.includes(`_`))?(this.options.load!==`languageOnly`&&i(this.formatLanguageCode(e)),this.options.load!==`languageOnly`&&this.options.load!==`currentOnly`&&i(this.getScriptPartFromCode(e)),this.options.load!==`currentOnly`&&i(this.getLanguagePartFromCode(e))):W(e)&&i(this.formatLanguageCode(e)),n.forEach(e=>{r.includes(e)||i(this.formatLanguageCode(e))}),r}},Ve={zero:0,one:1,two:2,few:3,many:4,other:5},He={select:e=>e===1?`one`:`other`,resolvedOptions:()=>({pluralCategories:[`one`,`other`]})},Ue=class{constructor(e,t={}){this.languageUtils=e,this.options=t,this.logger=J.create(`pluralResolver`),this.pluralRulesCache={}}clearCache(){this.pluralRulesCache={}}getRule(e,t={}){let n=Ae(e===`dev`?`en`:e),r=t.ordinal?`ordinal`:`cardinal`,i=JSON.stringify({cleanedCode:n,type:r});if(i in this.pluralRulesCache)return this.pluralRulesCache[i];let a;try{a=new Intl.PluralRules(n,{type:r})}catch{if(typeof Intl>`u`)return this.logger.error(`No Intl support, please use an Intl polyfill!`),He;if(!e.match(/-|_/))return He;let n=this.languageUtils.getLanguagePartFromCode(e);a=this.getRule(n,t)}return this.pluralRulesCache[i]=a,a}needsPlural(e,t={}){let n=this.getRule(e,t);return n||=this.getRule(`dev`,t),n?.resolvedOptions().pluralCategories.length>1}getPluralFormsOfKey(e,t,n={}){return this.getSuffixes(e,n).map(e=>`${t}${e}`)}getSuffixes(e,t={}){let n=this.getRule(e,t);return n||=this.getRule(`dev`,t),n?n.resolvedOptions().pluralCategories.sort((e,t)=>Ve[e]-Ve[t]).map(e=>`${this.options.prepend}${t.ordinal?`ordinal${this.options.prepend}`:``}${e}`):[]}getSuffix(e,t,n={}){let r=this.getRule(e,n);return r?`${this.options.prepend}${n.ordinal?`ordinal${this.options.prepend}`:``}${r.select(t)}`:(this.logger.warn(`no plural rule found for: ${e}`),this.getSuffix(`dev`,t,n))}},We=(e,t,n,r=`.`,i=!0)=>{let a=be(e,t,n);return!a&&i&&W(n)&&(a=ke(e,n,r),a===void 0&&(a=ke(t,n,r))),a},Ge=e=>e.replace(/\$/g,`$$$$`),Ke=class{constructor(e={}){this.logger=J.create(`interpolator`),this.options=e,this.format=e?.interpolation?.format||(e=>e),this.init(e)}init(e={}){e.interpolation||={escapeValue:!0};let{escape:t,escapeValue:n,useRawValueToEscape:r,prefix:i,prefixEscaped:a,suffix:o,suffixEscaped:s,formatSeparator:c,unescapeSuffix:l,unescapePrefix:u,nestingPrefix:d,nestingPrefixEscaped:f,nestingSuffix:p,nestingSuffixEscaped:m,nestingOptionsSeparator:h,maxReplaces:g,alwaysFormat:_}=e.interpolation;this.escape=t===void 0?we:t,this.escapeValue=n===void 0||n,this.useRawValueToEscape=r!==void 0&&r,this.prefix=i?Se(i):a||`{{`,this.suffix=o?Se(o):s||`}}`,this.formatSeparator=c||`,`,this.unescapePrefix=l?``:u?Se(u):`-`,this.unescapeSuffix=this.unescapePrefix?``:l?Se(l):``,this.nestingPrefix=d?Se(d):f||Se(`$t(`),this.nestingSuffix=p?Se(p):m||Se(`)`),this.nestingOptionsSeparator=h||`,`,this.maxReplaces=g||1e3,this.alwaysFormat=_!==void 0&&_,this.resetRegExp()}reset(){this.options&&this.init(this.options)}resetRegExp(){let e=(e,t)=>e?.source===t?(e.lastIndex=0,e):new RegExp(t,`g`);this.regexp=e(this.regexp,`${this.prefix}(.+?)${this.suffix}`),this.regexpUnescape=e(this.regexpUnescape,`${this.prefix}${this.unescapePrefix}(.+?)${this.unescapeSuffix}${this.suffix}`),this.nestingRegexp=e(this.nestingRegexp,`${this.nestingPrefix}((?:[^()"']+|"[^"]*"|'[^']*'|\\((?:[^()]|"[^"]*"|'[^']*')*\\))*?)${this.nestingSuffix}`)}interpolate(e,t,n,r){let i,a,o,s=this.options&&this.options.interpolation&&this.options.interpolation.defaultVariables||{},c=e=>{if(!e.includes(this.formatSeparator)){let i=We(t,s,e,this.options.keySeparator,this.options.ignoreJSONStructure);return this.alwaysFormat?this.format(i,void 0,n,{...r,...t,interpolationkey:e}):i}let i=e.split(this.formatSeparator),a=i.shift().trim(),o=i.join(this.formatSeparator).trim();return this.format(We(t,s,a,this.options.keySeparator,this.options.ignoreJSONStructure),o,n,{...r,...t,interpolationkey:a})};this.resetRegExp(),!this.escapeValue&&typeof e==`string`&&/\$t\([^)]*\{[^}]*\{\{/.test(e)&&this.logger.warn(`nesting options string contains interpolated variables with escapeValue: false — if any of those values are attacker-controlled they can inject additional nesting options (e.g. redirect lng/ns). Sanitise untrusted input before passing it to t(), or keep escapeValue: true.`);let l=r?.missingInterpolationHandler||this.options.missingInterpolationHandler,u=r?.interpolation?.skipOnVariables===void 0?this.options.interpolation.skipOnVariables:r.interpolation.skipOnVariables;return[{regex:this.regexpUnescape,safeValue:e=>e},{regex:this.regexp,safeValue:e=>this.escapeValue?this.escape(e):e}].forEach(t=>{for(o=0;i=t.regex.exec(e);){let n=i[1].trim();if(a=c(n),a===void 0){if(typeof l==`function`){let t=l(e,i,r);a=W(t)?t:``}else if(r&&Object.prototype.hasOwnProperty.call(r,n))a=``;else if(u){a=i[0];continue}else this.logger.warn(`missed to pass in variable ${n} for interpolating ${e}`),a=``}else!W(a)&&!this.useRawValueToEscape&&(a=pe(a));let s=t.safeValue(a);if(e=e.replace(i[0],Ge(s)),u?(t.regex.lastIndex+=s.length,t.regex.lastIndex-=i[0].length):t.regex.lastIndex=0,o++,o>=this.maxReplaces)break}}),e}nest(e,t,n={}){let r,i,a,o=(e,t)=>{let n=this.nestingOptionsSeparator;if(!e.includes(n))return e;let r=e.split(RegExp(`${Se(n)}[ ]*{`)),i=`{${r[1]}`;e=r[0],i=this.interpolate(i,a);let o=i.match(/'/g),s=i.match(/"/g);((o?.length??0)%2==0&&!s||(s?.length??0)%2!=0)&&(i=i.replace(/'/g,`"`));try{a=JSON.parse(i),t&&(a={...t,...a})}catch(t){return this.logger.warn(`failed parsing options string in nesting for key ${e}`,t),`${e}${n}${i}`}return a.defaultValue&&a.defaultValue.includes(this.prefix)&&delete a.defaultValue,e};for(;r=this.nestingRegexp.exec(e);){let s=[];a={...n},a=a.replace&&!W(a.replace)?a.replace:a,a.applyPostProcessor=!1,delete a.defaultValue;let c=/{.*}/s.test(r[1])?r[1].lastIndexOf(`}`)+1:r[1].indexOf(this.formatSeparator);if(c!==-1&&(s=r[1].slice(c).split(this.formatSeparator).map(e=>e.trim()).filter(Boolean),r[1]=r[1].slice(0,c)),i=t(o.call(this,r[1].trim(),a),a),i&&r[0]===e&&!W(i))return i;W(i)||(i=pe(i)),i||=(this.logger.warn(`missed to resolve ${r[1]} for nesting ${e}`),``),s.length&&(i=s.reduce((e,t)=>this.format(e,t,n.lng,{...n,interpolationkey:r[1].trim()}),i.trim())),e=e.replace(r[0],i),this.regexp.lastIndex=0}return e}},qe=e=>{let t=e.toLowerCase().trim(),n={};if(e.includes(`(`)){let r=e.split(`(`);t=r[0].toLowerCase().trim();let i=r[1].slice(0,-1);t===`currency`&&!i.includes(`:`)?n.currency||=i.trim():t===`relativetime`&&!i.includes(`:`)?n.range||=i.trim():i.split(`;`).forEach(e=>{if(e){let[t,...r]=e.split(`:`),i=r.join(`:`).trim().replace(/^'+|'+$/g,``),a=t.trim();n[a]||(n[a]=i),i===`false`&&(n[a]=!1),i===`true`&&(n[a]=!0),isNaN(i)||(n[a]=parseInt(i,10))}})}return{formatName:t,formatOptions:n}},Je=e=>{let t={};return(n,r,i)=>{let a=i;i&&i.interpolationkey&&i.formatParams&&i.formatParams[i.interpolationkey]&&i[i.interpolationkey]&&(a={...a,[i.interpolationkey]:void 0});let o=r+JSON.stringify(a),s=t[o];return s||(s=e(Ae(r),i),t[o]=s),s(n)}},Ye=e=>(t,n,r)=>e(Ae(n),r)(t),Xe=class{constructor(e={}){this.logger=J.create(`formatter`),this.options=e,this.init(e)}init(e,t={interpolation:{}}){this.formatSeparator=t.interpolation.formatSeparator||`,`;let n=t.cacheInBuiltFormats?Je:Ye;this.formats={number:n((e,t)=>{let n=new Intl.NumberFormat(e,{...t});return e=>n.format(e)}),currency:n((e,t)=>{let n=new Intl.NumberFormat(e,{...t,style:`currency`});return e=>n.format(e)}),datetime:n((e,t)=>{let n=new Intl.DateTimeFormat(e,{...t});return e=>n.format(e)}),relativetime:n((e,t)=>{let n=new Intl.RelativeTimeFormat(e,{...t});return e=>n.format(e,t.range||`day`)}),list:n((e,t)=>{let n=new Intl.ListFormat(e,{...t});return e=>n.format(e)})}}add(e,t){this.formats[e.toLowerCase().trim()]=t}addCached(e,t){this.formats[e.toLowerCase().trim()]=Je(t)}format(e,t,n,r={}){if(!t||e==null)return e;let i=t.split(this.formatSeparator),a=[];for(let e=0;e<i.length;e++){let t=i[e];for(;t.indexOf(`(`)>-1&&!t.includes(`)`)&&e+1<i.length;)t=`${t}${this.formatSeparator}${i[++e]}`;a.push(t)}return a.reduce((e,t)=>{let{formatName:i,formatOptions:a}=qe(t);if(this.formats[i]){let t=e;try{let o=r?.formatParams?.[r.interpolationkey]||{},s=o.locale||o.lng||r.locale||r.lng||n;t=this.formats[i](e,s,{...a,...r,...o})}catch(e){this.logger.warn(e)}return t}return this.logger.warn(`there was no format function for ${i}`),e},e)}},Ze=(e,t)=>{e.pending[t]!==void 0&&(delete e.pending[t],e.pendingCount--)},Qe=class extends Me{constructor(e,t,n,r={}){super(),this.backend=e,this.store=t,this.services=n,this.languageUtils=n.languageUtils,this.options=r,this.logger=J.create(`backendConnector`),this.waitingReads=[],this.maxParallelReads=r.maxParallelReads||10,this.readingCalls=0,this.maxRetries=r.maxRetries>=0?r.maxRetries:5,this.retryTimeout=r.retryTimeout>=1?r.retryTimeout:350,this.state={},this.queue=[],this.backend?.init?.(n,r.backend,r)}queueLoad(e,t,n,r){let i={},a={},o={},s={};return e.forEach(e=>{let r=!0;t.forEach(t=>{let o=`${e}|${t}`;!n.reload&&this.store.hasResourceBundle(e,t)?this.state[o]=2:this.state[o]<0||(this.state[o]===1?a[o]===void 0&&(a[o]=!0):(this.state[o]=1,r=!1,a[o]===void 0&&(a[o]=!0),i[o]===void 0&&(i[o]=!0),s[t]===void 0&&(s[t]=!0)))}),r||(o[e]=!0)}),(Object.keys(i).length||Object.keys(a).length)&&this.queue.push({pending:a,pendingCount:Object.keys(a).length,loaded:{},errors:[],callback:r}),{toLoad:Object.keys(i),pending:Object.keys(a),toLoadLanguages:Object.keys(o),toLoadNamespaces:Object.keys(s)}}loaded(e,t,n){let r=e.split(`|`),i=r[0],a=r[1];t&&this.emit(`failedLoading`,i,a,t),!t&&n&&this.store.addResourceBundle(i,a,n,void 0,void 0,{skipCopy:!0}),this.state[e]=t?-1:2,t&&n&&(this.state[e]=0);let o={};this.queue.forEach(n=>{q(n.loaded,[i],a),Ze(n,e),t&&n.errors.push(t),n.pendingCount===0&&!n.done&&(Object.keys(n.loaded).forEach(e=>{o[e]||(o[e]={});let t=n.loaded[e];t.length&&t.forEach(t=>{o[e][t]===void 0&&(o[e][t]=!0)})}),n.done=!0,n.errors.length?n.callback(n.errors):n.callback())}),this.emit(`loaded`,o),this.queue=this.queue.filter(e=>!e.done)}read(e,t,n,r=0,i=this.retryTimeout,a){if(!e.length)return a(null,{});if(this.readingCalls>=this.maxParallelReads){this.waitingReads.push({lng:e,ns:t,fcName:n,tried:r,wait:i,callback:a});return}this.readingCalls++;let o=(o,s)=>{if(this.readingCalls--,this.waitingReads.length>0){let e=this.waitingReads.shift();this.read(e.lng,e.ns,e.fcName,e.tried,e.wait,e.callback)}o&&s&&r<this.maxRetries?setTimeout(()=>{this.read(e,t,n,r+1,i*2,a)},i):a(o,s)},s=this.backend[n].bind(this.backend);if(s.length===2)try{let n=s(e,t);n&&typeof n.then==`function`?n.then(e=>o(null,e)).catch(o):o(null,n)}catch(e){o(e)}else return s(e,t,o)}prepareLoading(e,t,n={},r){if(!this.backend)return this.logger.warn(`No backend was added via i18next.use. Will not load resources.`),r&&r();W(e)&&(e=this.languageUtils.toResolveHierarchy(e)),W(t)&&(t=[t]);let i=this.queueLoad(e,t,n,r);if(!i.toLoad.length)return i.pending.length||r(),null;i.toLoad.forEach(e=>{this.loadOne(e)})}load(e,t,n){this.prepareLoading(e,t,{},n)}reload(e,t,n){this.prepareLoading(e,t,{reload:!0},n)}loadOne(e,t=``){let n=e.split(`|`),r=n[0],i=n[1];this.read(r,i,`read`,void 0,void 0,(n,a)=>{n&&this.logger.warn(`${t}loading namespace ${i} for language ${r} failed`,n),!n&&a&&this.logger.log(`${t}loaded namespace ${i} for language ${r}`,a),this.loaded(e,n,a)})}saveMissing(e,t,n,r,i,a={},o=()=>{}){if(this.services?.utils?.hasLoadedNamespace&&!this.services?.utils?.hasLoadedNamespace(t))this.logger.warn(`did not save key "${n}" as the namespace "${t}" was not yet loaded`,`This means something IS WRONG in your setup. You access the t function before i18next.init / i18next.loadNamespace / i18next.changeLanguage was done. Wait for the callback or Promise to resolve before accessing it!!!`);else if(n!=null&&n!==``){if(this.backend?.create){let s={...a,isUpdate:i},c=this.backend.create.bind(this.backend);if(c.length<6)try{let i;i=c.length===5?c(e,t,n,r,s):c(e,t,n,r),i&&typeof i.then==`function`?i.then(e=>o(null,e)).catch(o):o(null,i)}catch(e){o(e)}else c(e,t,n,r,o,s)}e&&e[0]&&this.store.addResource(e[0],t,n,r)}}},$e=()=>({debug:!1,initAsync:!0,ns:[`translation`],defaultNS:[`translation`],fallbackLng:[`dev`],fallbackNS:!1,supportedLngs:!1,nonExplicitSupportedLngs:!1,load:`all`,preload:!1,keySeparator:`.`,nsSeparator:`:`,pluralSeparator:`_`,contextSeparator:`_`,enableSelector:!1,partialBundledLanguages:!1,saveMissing:!1,updateMissing:!1,saveMissingTo:`fallback`,saveMissingPlurals:!0,missingKeyHandler:!1,missingInterpolationHandler:!1,postProcess:!1,postProcessPassResolved:!1,returnNull:!1,returnEmptyString:!0,returnObjects:!1,joinArrays:!1,returnedObjectHandler:!1,parseMissingKeyHandler:!1,appendNamespaceToMissingKey:!1,appendNamespaceToCIMode:!1,overloadTranslationOptionHandler:e=>{let t={};if(typeof e[1]==`object`&&(t=e[1]),W(e[1])&&(t.defaultValue=e[1]),W(e[2])&&(t.tDescription=e[2]),typeof e[2]==`object`||typeof e[3]==`object`){let n=e[3]||e[2];Object.keys(n).forEach(e=>{t[e]=n[e]})}return t},interpolation:{escapeValue:!0,prefix:`{{`,suffix:`}}`,formatSeparator:`,`,unescapePrefix:`-`,nestingPrefix:`$t(`,nestingSuffix:`)`,nestingOptionsSeparator:`,`,maxReplaces:1e3,skipOnVariables:!0},cacheInBuiltFormats:!0}),et=e=>(W(e.ns)&&(e.ns=[e.ns]),W(e.fallbackLng)&&(e.fallbackLng=[e.fallbackLng]),W(e.fallbackNS)&&(e.fallbackNS=[e.fallbackNS]),e.supportedLngs&&!e.supportedLngs.includes(`cimode`)&&(e.supportedLngs=e.supportedLngs.concat([`cimode`])),e),tt=()=>{},nt=e=>{Object.getOwnPropertyNames(Object.getPrototypeOf(e)).forEach(t=>{typeof e[t]==`function`&&(e[t]=e[t].bind(e))})},Y=class e extends Me{constructor(e={},t){if(super(),this.options=et(e),this.services={},this.logger=J,this.modules={external:[]},nt(this),t&&!this.isInitialized&&!e.isClone){if(!this.options.initAsync)return this.init(e,t),this;setTimeout(()=>{this.init(e,t)},0)}}init(e={},t){this.isInitializing=!0,typeof e==`function`&&(t=e,e={}),e.defaultNS==null&&e.ns&&(W(e.ns)?e.defaultNS=e.ns:e.ns.includes(`translation`)||(e.defaultNS=e.ns[0]));let n=$e();this.options={...n,...this.options,...et(e)},this.options.interpolation={...n.interpolation,...this.options.interpolation},e.keySeparator!==void 0&&(this.options.userDefinedKeySeparator=e.keySeparator),e.nsSeparator!==void 0&&(this.options.userDefinedNsSeparator=e.nsSeparator),typeof this.options.overloadTranslationOptionHandler!=`function`&&(this.options.overloadTranslationOptionHandler=n.overloadTranslationOptionHandler);let r=e=>e?typeof e==`function`?new e:e:null;if(!this.options.isClone){this.modules.logger?J.init(r(this.modules.logger),this.options):J.init(null,this.options);let e;e=this.modules.formatter?this.modules.formatter:Xe;let t=new Be(this.options);this.store=new Ne(this.options.resources,this.options);let n=this.services;n.logger=J,n.resourceStore=this.store,n.languageUtils=t,n.pluralResolver=new Ue(t,{prepend:this.options.pluralSeparator}),e&&(n.formatter=r(e),n.formatter.init&&n.formatter.init(n,this.options),this.options.interpolation.format=n.formatter.format.bind(n.formatter)),n.interpolator=new Ke(this.options),n.utils={hasLoadedNamespace:this.hasLoadedNamespace.bind(this)},n.backendConnector=new Qe(r(this.modules.backend),n.resourceStore,n,this.options),n.backendConnector.on(`*`,(e,...t)=>{this.emit(e,...t)}),this.modules.languageDetector&&(n.languageDetector=r(this.modules.languageDetector),n.languageDetector.init&&n.languageDetector.init(n,this.options.detection,this.options)),this.modules.i18nFormat&&(n.i18nFormat=r(this.modules.i18nFormat),n.i18nFormat.init&&n.i18nFormat.init(this)),this.translator=new ze(this.services,this.options),this.translator.on(`*`,(e,...t)=>{this.emit(e,...t)}),this.modules.external.forEach(e=>{e.init&&e.init(this)})}if(this.format=this.options.interpolation.format,t||=tt,this.options.fallbackLng&&!this.services.languageDetector&&!this.options.lng){let e=this.services.languageUtils.getFallbackCodes(this.options.fallbackLng);e.length>0&&e[0]!==`dev`&&(this.options.lng=e[0])}!this.services.languageDetector&&!this.options.lng&&this.logger.warn(`init: no languageDetector is used and no lng is defined`),[`getResource`,`hasResourceBundle`,`getResourceBundle`,`getDataByLanguage`].forEach(e=>{this[e]=(...t)=>this.store[e](...t)}),[`addResource`,`addResources`,`addResourceBundle`,`removeResourceBundle`].forEach(e=>{this[e]=(...t)=>(this.store[e](...t),this)});let i=G(),a=()=>{let e=(e,n)=>{this.isInitializing=!1,this.isInitialized&&!this.initializedStoreOnce&&this.logger.warn(`init: i18next is already initialized. You should call init just once!`),this.isInitialized=!0,this.options.isClone||this.logger.log(`initialized`,this.options),this.emit(`initialized`,this.options),i.resolve(n),t(e,n)};if((this.languages||this.isLanguageChangingTo)&&!this.isInitialized)return e(null,this.t.bind(this));this.changeLanguage(this.options.lng,e)};return this.options.resources||!this.options.initAsync?a():setTimeout(a,0),i}loadResources(e,t=tt){let n=t,r=W(e)?e:this.language;if(typeof e==`function`&&(n=e),!this.options.resources||this.options.partialBundledLanguages){if(r?.toLowerCase()===`cimode`&&(!this.options.preload||this.options.preload.length===0))return n();let e=[],t=t=>{t&&t!==`cimode`&&this.services.languageUtils.toResolveHierarchy(t).forEach(t=>{t!==`cimode`&&(e.includes(t)||e.push(t))})};r?t(r):this.services.languageUtils.getFallbackCodes(this.options.fallbackLng).forEach(e=>t(e)),this.options.preload?.forEach?.(e=>t(e)),this.services.backendConnector.load(e,this.options.ns,e=>{!e&&!this.resolvedLanguage&&this.language&&this.setResolvedLanguage(this.language),n(e)})}else n(null)}reloadResources(e,t,n){let r=G();return typeof e==`function`&&(n=e,e=void 0),typeof t==`function`&&(n=t,t=void 0),e||=this.languages,t||=this.options.ns,n||=tt,this.services.backendConnector.reload(e,t,e=>{r.resolve(),n(e)}),r}use(e){if(!e)throw Error(`You are passing an undefined module! Please check the object you are passing to i18next.use()`);if(!e.type)throw Error(`You are passing a wrong module! Please check the object you are passing to i18next.use()`);return e.type===`backend`&&(this.modules.backend=e),(e.type===`logger`||e.log&&e.warn&&e.error)&&(this.modules.logger=e),e.type===`languageDetector`&&(this.modules.languageDetector=e),e.type===`i18nFormat`&&(this.modules.i18nFormat=e),e.type===`postProcessor`&&Pe.addPostProcessor(e),e.type===`formatter`&&(this.modules.formatter=e),e.type===`3rdParty`&&this.modules.external.push(e),this}setResolvedLanguage(e){if(e&&this.languages&&![`cimode`,`dev`].includes(e)){for(let e=0;e<this.languages.length;e++){let t=this.languages[e];if(![`cimode`,`dev`].includes(t)&&this.store.hasLanguageSomeTranslations(t)){this.resolvedLanguage=t;break}}!this.resolvedLanguage&&!this.languages.includes(e)&&this.store.hasLanguageSomeTranslations(e)&&(this.resolvedLanguage=e,this.languages.unshift(e))}}changeLanguage(e,t){this.isLanguageChangingTo=e;let n=G();this.emit(`languageChanging`,e);let r=e=>{this.language=e,this.languages=this.services.languageUtils.toResolveHierarchy(e),this.resolvedLanguage=void 0,this.setResolvedLanguage(e)},i=(i,a)=>{a?this.isLanguageChangingTo===e&&(r(a),this.translator.changeLanguage(a),this.isLanguageChangingTo=void 0,this.emit(`languageChanged`,a),this.logger.log(`languageChanged`,a)):this.isLanguageChangingTo=void 0,n.resolve((...e)=>this.t(...e)),t&&t(i,(...e)=>this.t(...e))},a=t=>{!e&&!t&&this.services.languageDetector&&(t=[]);let n=W(t)?t:t&&t[0],a=this.store.hasLanguageSomeTranslations(n)?n:this.services.languageUtils.getBestMatchFromCodes(W(t)?[t]:t);a&&(this.language||r(a),this.translator.language||this.translator.changeLanguage(a),this.services.languageDetector?.cacheUserLanguage?.(a)),this.loadResources(a,e=>{i(e,a)})};return!e&&this.services.languageDetector&&!this.services.languageDetector.async?a(this.services.languageDetector.detect()):!e&&this.services.languageDetector&&this.services.languageDetector.async?this.services.languageDetector.detect.length===0?this.services.languageDetector.detect().then(a):this.services.languageDetector.detect(a):a(e),n}getFixedT(e,t,n,r){let i=r?.scopeNs,a=(e,t,...r)=>{let o;o=typeof t==`object`?{...t}:this.options.overloadTranslationOptionHandler([e,t].concat(r)),o.lng=o.lng||a.lng,o.lngs=o.lngs||a.lngs;let s=o.ns!==void 0&&o.ns!==null;o.ns=o.ns||a.ns,o.keyPrefix!==``&&(o.keyPrefix=o.keyPrefix||n||a.keyPrefix);let c={...this.options,...o};Array.isArray(i)&&!s&&(c.ns=i),typeof o.keyPrefix==`function`&&(o.keyPrefix=Le(o.keyPrefix,c));let l=this.options.keySeparator||`.`,u;return o.keyPrefix&&Array.isArray(e)?u=e.map(e=>(typeof e==`function`&&(e=Le(e,c)),`${o.keyPrefix}${l}${e}`)):(typeof e==`function`&&(e=Le(e,c)),u=o.keyPrefix?`${o.keyPrefix}${l}${e}`:e),this.t(u,o)};return W(e)?a.lng=e:a.lngs=e,a.ns=t,a.keyPrefix=n,a}t(...e){return this.translator?.translate(...e)}exists(...e){return this.translator?.exists(...e)}setDefaultNamespace(e){this.options.defaultNS=e}hasLoadedNamespace(e,t={}){if(!this.isInitialized)return this.logger.warn(`hasLoadedNamespace: i18next was not initialized`,this.languages),!1;if(!this.languages||!this.languages.length)return this.logger.warn(`hasLoadedNamespace: i18n.languages were undefined or empty`,this.languages),!1;let n=t.lng||this.resolvedLanguage||this.languages[0],r=this.options?this.options.fallbackLng:!1,i=this.languages[this.languages.length-1];if(n.toLowerCase()===`cimode`)return!0;let a=(e,t)=>{let n=this.services.backendConnector.state[`${e}|${t}`];return n===-1||n===0||n===2};if(t.precheck){let e=t.precheck(this,a);if(e!==void 0)return e}return!!(this.hasResourceBundle(n,e)||!this.services.backendConnector.backend||this.options.resources&&!this.options.partialBundledLanguages||a(n,e)&&(!r||a(i,e)))}loadNamespaces(e,t){let n=G();return this.options.ns?(W(e)&&(e=[e]),e.forEach(e=>{this.options.ns.includes(e)||this.options.ns.push(e)}),this.loadResources(e=>{n.resolve(),t&&t(e)}),n):(t&&t(),Promise.resolve())}loadLanguages(e,t){let n=G();W(e)&&(e=[e]);let r=this.options.preload||[],i=e.filter(e=>!r.includes(e)&&this.services.languageUtils.isSupportedCode(e));return i.length?(this.options.preload=r.concat(i),this.loadResources(e=>{n.resolve(),t&&t(e)}),n):(t&&t(),Promise.resolve())}dir(e){if(e||=this.resolvedLanguage||(this.languages?.length>0?this.languages[0]:this.language),!e)return`rtl`;try{let t=new Intl.Locale(e);if(t&&t.getTextInfo){let e=t.getTextInfo();if(e&&e.direction)return e.direction}}catch{}let t=`ar.shu.sqr.ssh.xaa.yhd.yud.aao.abh.abv.acm.acq.acw.acx.acy.adf.ads.aeb.aec.afb.ajp.apc.apd.arb.arq.ars.ary.arz.auz.avl.ayh.ayl.ayn.ayp.bbz.pga.he.iw.ps.pbt.pbu.pst.prp.prd.ug.ur.ydd.yds.yih.ji.yi.hbo.men.xmn.fa.jpr.peo.pes.prs.dv.sam.ckb`.split(`.`),n=this.services?.languageUtils||new Be($e());return e.toLowerCase().indexOf(`-latn`)>1?`ltr`:t.includes(n.getLanguagePartFromCode(e))||e.toLowerCase().indexOf(`-arab`)>1?`rtl`:`ltr`}static createInstance(t={},n){let r=new e(t,n);return r.createInstance=e.createInstance,r}cloneInstance(t={},n=tt){let r=t.forkResourceStore;r&&delete t.forkResourceStore;let i={...this.options,...t,isClone:!0},a=new e(i);if((t.debug!==void 0||t.prefix!==void 0)&&(a.logger=a.logger.clone(t)),[`store`,`services`,`language`].forEach(e=>{a[e]=this[e]}),a.services={...this.services},a.services.utils={hasLoadedNamespace:a.hasLoadedNamespace.bind(a)},r&&(a.store=new Ne(Object.keys(this.store.data).reduce((e,t)=>(e[t]={...this.store.data[t]},e[t]=Object.keys(e[t]).reduce((n,r)=>(n[r]={...e[t][r]},n),e[t]),e),{}),i),a.services.resourceStore=a.store),t.interpolation){let e={...$e().interpolation,...this.options.interpolation,...t.interpolation},n={...i,interpolation:e};a.services.interpolator=new Ke(n)}return a.translator=new ze(a.services,i),a.translator.on(`*`,(e,...t)=>{a.emit(e,...t)}),a.init(i,n),a.translator.options=i,a.translator.backendConnector.services.utils={hasLoadedNamespace:a.hasLoadedNamespace.bind(a)},a}toJSON(){return{options:this.options,store:this.store,language:this.language,languages:this.languages,resolvedLanguage:this.resolvedLanguage}}}.createInstance();Y.createInstance,Y.dir,Y.init,Y.loadResources,Y.reloadResources,Y.use,Y.changeLanguage,Y.getFixedT,Y.t,Y.exists,Y.setDefaultNamespace,Y.hasLoadedNamespace,Y.loadNamespaces,Y.loadLanguages;var rt,it=async function(n,r){n?rt=n:navigator.userLanguage?rt=navigator.userLanguage:navigator.language&&(rt=navigator.language),!r.includes(rt)&&rt!==`test`&&(rt=`en`);let i=await t(Object.assign({"./locale/lang.af.js":()=>e(()=>import(`./lang.af-DtyHx7Xd.js`),[]),"./locale/lang.ar.js":()=>e(()=>import(`./lang.ar-DRkaNfGw.js`),[]),"./locale/lang.az.js":()=>e(()=>import(`./lang.az-B2lOsvIc.js`),[]),"./locale/lang.be.js":()=>e(()=>import(`./lang.be-CiP2jN6V.js`),[]),"./locale/lang.bg.js":()=>e(()=>import(`./lang.bg-3v8bP0zl.js`),[]),"./locale/lang.ca.js":()=>e(()=>import(`./lang.ca-XrqQDSi7.js`),[]),"./locale/lang.cs.js":()=>e(()=>import(`./lang.cs-B8MlAYYN.js`),[]),"./locale/lang.cy.js":()=>e(()=>import(`./lang.cy-DLlU6dcj.js`),[]),"./locale/lang.da.js":()=>e(()=>import(`./lang.da-DXs4upPS.js`),[]),"./locale/lang.de.js":()=>e(()=>import(`./lang.de-CvOgGD6L.js`),[]),"./locale/lang.el.js":()=>e(()=>import(`./lang.el-DgM7VAJO.js`),[]),"./locale/lang.en.js":()=>e(()=>import(`./lang.en-C1eKJAAl.js`),[]),"./locale/lang.es.js":()=>e(()=>import(`./lang.es-zQHU-qmG.js`),[]),"./locale/lang.et.js":()=>e(()=>import(`./lang.et-Bsg9a6nY.js`),[]),"./locale/lang.fa.js":()=>e(()=>import(`./lang.fa-Bx96Z6nK.js`),[]),"./locale/lang.fi.js":()=>e(()=>import(`./lang.fi-CP3cHuTM.js`),[]),"./locale/lang.fr.js":()=>e(()=>import(`./lang.fr-axIGEWFc.js`),[]),"./locale/lang.fy.js":()=>e(()=>import(`./lang.fy-DP8RH1Pz.js`),[]),"./locale/lang.ga.js":()=>e(()=>import(`./lang.ga-BaBxUuGK.js`),[]),"./locale/lang.gl.js":()=>e(()=>import(`./lang.gl-CsiMIWg7.js`),[]),"./locale/lang.he.js":()=>e(()=>import(`./lang.he-CdEa9UJ0.js`),[]),"./locale/lang.hi.js":()=>e(()=>import(`./lang.hi-2epGyqnp.js`),[]),"./locale/lang.hr.js":()=>e(()=>import(`./lang.hr-DkIueaDW.js`),[]),"./locale/lang.hu.js":()=>e(()=>import(`./lang.hu-jet0IyJx.js`),[]),"./locale/lang.hy.js":()=>e(()=>import(`./lang.hy-CjskxrxJ.js`),[]),"./locale/lang.id.js":()=>e(()=>import(`./lang.id-DRSpYE1T.js`),[]),"./locale/lang.is.js":()=>e(()=>import(`./lang.is-CG3VdAbo.js`),[]),"./locale/lang.it.js":()=>e(()=>import(`./lang.it-BOU_LhIU.js`),[]),"./locale/lang.ja.js":()=>e(()=>import(`./lang.ja-DX1S8G76.js`),[]),"./locale/lang.ko.js":()=>e(()=>import(`./lang.ko-bvLedyx7.js`),[]),"./locale/lang.lt.js":()=>e(()=>import(`./lang.lt-C2726ro4.js`),[]),"./locale/lang.lv.js":()=>e(()=>import(`./lang.lv-Dfmbx_D4.js`),[]),"./locale/lang.mk.js":()=>e(()=>import(`./lang.mk-D7GxRBCd.js`),[]),"./locale/lang.ms.js":()=>e(()=>import(`./lang.ms-DoZDVqyr.js`),[]),"./locale/lang.mt.js":()=>e(()=>import(`./lang.mt-MCQUTrYP.js`),[]),"./locale/lang.nl.js":()=>e(()=>import(`./lang.nl-eS66J10m.js`),[]),"./locale/lang.no.js":()=>e(()=>import(`./lang.no-Buy3gujD.js`),[]),"./locale/lang.pl.js":()=>e(()=>import(`./lang.pl-DlHUZPvc.js`),[]),"./locale/lang.pt-BR.js":()=>e(()=>import(`./lang.pt-BR-Ot_3UJRg.js`),[]),"./locale/lang.pt-PT.js":()=>e(()=>import(`./lang.pt-PT-Bne9XEOm.js`),[]),"./locale/lang.ro.js":()=>e(()=>import(`./lang.ro-BqwhihRd.js`),[]),"./locale/lang.ru.js":()=>e(()=>import(`./lang.ru-BjJHEfxV.js`),[]),"./locale/lang.sk.js":()=>e(()=>import(`./lang.sk-BWU-dr80.js`),[]),"./locale/lang.sl.js":()=>e(()=>import(`./lang.sl-D2JTsjWL.js`),[]),"./locale/lang.sq.js":()=>e(()=>import(`./lang.sq-CNEXwNnA.js`),[]),"./locale/lang.sr.js":()=>e(()=>import(`./lang.sr-C6R3lb2F.js`),[]),"./locale/lang.sv.js":()=>e(()=>import(`./lang.sv-BV3xCzpY.js`),[]),"./locale/lang.sw.js":()=>e(()=>import(`./lang.sw-CW6XIEOc.js`),[]),"./locale/lang.test.js":()=>e(()=>import(`./lang.test-Dgu_Jvxw.js`),[]),"./locale/lang.th.js":()=>e(()=>import(`./lang.th-C6mlR51E.js`),[]),"./locale/lang.tl.js":()=>e(()=>import(`./lang.tl-CmNIUP40.js`),[]),"./locale/lang.tr.js":()=>e(()=>import(`./lang.tr-xd4ZfZr2.js`),[]),"./locale/lang.uk.js":()=>e(()=>import(`./lang.uk-DaV9gO1W.js`),[]),"./locale/lang.vi.js":()=>e(()=>import(`./lang.vi-CefSbsFl.js`),[]),"./locale/lang.yi.js":()=>e(()=>import(`./lang.yi-Dl9jsdxQ.js`),[]),"./locale/lang.zh-CN.js":()=>e(()=>import(`./lang.zh-CN-Ef_0q-cZ.js`),[]),"./locale/lang.zh-HK.js":()=>e(()=>import(`./lang.zh-HK-jid2ZsLE.js`),[]),"./locale/lang.zh-TW.js":()=>e(()=>import(`./lang.zh-TW-CGcgMxHF.js`),[])}),`./locale/lang.${encodeURIComponent(rt)}.js`,3);return Y.init({lng:rt,debug:!1,resources:{[rt]:{translation:i.default}}}),{langParam:rt,i18next:Y}},X=function(e){return Y.t(e)},at=document.createElement(`template`);at.innerHTML=`
  <style>
  @keyframes btnHover {
    from {
      background-color: var(--main-bg-color);
    }

    to {
      background-color: var(--icon-bg-color-hover);
    }
  }
  :host(:hover) :not(.disabled)
  {
    animation: btnHover 0.2s forwards;
  }
  div
  {
    height: 24px;
    width: 24px;
    margin: 4px 1px 4px;
    padding: 3px;
    background-color: var(--icon-bg-color);
    cursor: pointer;
    border-radius: 3px;
  }
  .small {
    width: 14px;
    height: 14px;
    padding: 1px;
    border-radius: 1px;
  }
  img {
    border: none;
    width: 100%;
    height: 100%;
  }
  .pressed {
    background-color: var(--icon-bg-color-hover);
  }
  .disabled {
    opacity: 0.3;
    cursor: default;
  }
  </style>
  <div title="title">
    <img alt="icon">
  </div>
`;var ot=class extends HTMLElement{constructor(){super(),this._shadowRoot=this.attachShadow({mode:`open`}),this._shadowRoot.append(at.content.cloneNode(!0)),this.$div=this._shadowRoot.querySelector(`div`),this.$img=this._shadowRoot.querySelector(`img`),this.imgPath=svgEditor.configObj.curConfig.imgPath}static get observedAttributes(){return[`title`,`src`,`pressed`,`disabled`,`size`,`style`]}attributeChangedCallback(e,t,n){if(t!==n)switch(e){case`title`:{let e=this.getAttribute(`shortcut`);this.$div.setAttribute(`title`,`${X(n)} ${e?`[${X(e)}]`:``}`)}break;case`style`:this.$div.style=n;break;case`src`:n.indexOf(`data:`)===-1?this.$img.setAttribute(`src`,this.imgPath+`/`+n):this.$img.setAttribute(`src`,n);break;case`pressed`:n===null?this.$div.classList.remove(`pressed`):this.$div.classList.add(`pressed`);break;case`size`:n===`small`?this.$div.classList.add(`small`):this.$div.classList.remove(`small`);break;case`disabled`:n?this.$div.classList.add(`disabled`):this.$div.classList.remove(`disabled`);break;default:console.error(`unknown attribute: ${e}`)}}get title(){return this.getAttribute(`title`)}set title(e){this.setAttribute(`title`,e)}get pressed(){return this.hasAttribute(`pressed`)}set pressed(e){e?this.setAttribute(`pressed`,`true`):this.removeAttribute(`pressed`)}get disabled(){return this.hasAttribute(`disabled`)}set disabled(e){e?this.setAttribute(`disabled`,`true`):this.removeAttribute(`disabled`)}get src(){return this.getAttribute(`src`)}set src(e){this.setAttribute(`src`,e)}get size(){return this.getAttribute(`size`)}set size(e){this.setAttribute(`size`,e)}connectedCallback(){let e=this.getAttribute(`shortcut`);e&&document.addEventListener(`keydown`,t=>{if(t.target.nodeName!==`BODY`)return;let n=`${t.metaKey?`meta+`:``}${t.ctrlKey?`ctrl+`:``}${t.shiftKey?`shift+`:``}${t.key.toUpperCase()}`;e.split(`/`).map(e=>e.trim()).includes(n)&&getComputedStyle(this).display!==`none`&&(this.click(),t.preventDefault())})}};customElements.define(`se-button`,ot);var st=class extends HTMLElement{constructor(){super(),this.imgPath=svgEditor.configObj.curConfig.imgPath,this.template=this.createTemplate(this.imgPath),this._shadowRoot=this.attachShadow({mode:`open`}),this._shadowRoot.append(this.template.content.cloneNode(!0)),this.$button=this._shadowRoot.querySelector(`.menu-button`),this.$handle=this._shadowRoot.querySelector(`.handle`),this.$overall=this._shadowRoot.querySelector(`.overall`),this.$img=this._shadowRoot.querySelector(`img`),this.$menu=this._shadowRoot.querySelector(`.menu`),this.$elements=this.$menu.lastElementChild.assignedElements(),document.addEventListener(`click`,e=>{this.opened&&=!1})}createTemplate(e){let t=document.createElement(`template`);return t.innerHTML=`
      <style>
        :host {
          position:relative;
        }
        @keyframes btnHover {
          from {
            background-color: transparent;
          }

          to {
            background-color: var(--icon-bg-color-hover);
          }
        }
        .overall .menu-button:hover {
          animation: btnHover 0.2s forwards;
        }
        img {
          border: none;
          width: 24px;
          height: 24px;
        }
        .overall.pressed .button-icon,
        .overall.pressed .handle {
          background-color: var(--icon-bg-color-hover) !important;
        }
        .overall.pressed .menu-button {
          background-color: var(--icon-bg-color-hover) !important;
        }
        .disabled {
          opacity: 0.3;
          cursor: default;
        }
        .menu-button {
          height: 24px;
          width: 24px;
          margin: 2px 1px 4px;
          padding: 3px;
          background-color: var(--icon-bg-color);
          cursor: pointer;
          position: relative;
          border-radius: 3px;
          overflow: hidden;
        }
        .handle {
          height: 8px;
          width: 8px;
          background-image: url(${e}/handle.svg);
          position:absolute;
          bottom: 0px;
          right: 0px;
        }
        .button-icon {
        }
        .menu {
          position: fixed;
          background: none !important;
          display:none;
          margin-left: 34px;
        }
        .open {
          display: flex;
        }
        .menu-item {
          align-content: flex-start;
          height: 24px;
          width: 24px;
          top:0px;
          left:0px;
        }
        .overall {
          background: none !important;
        }
      </style>

      <div class="overall">
        <div class="menu">
          <slot></slot>
        </div>
        <div class="menu-button">
          <img class="button-icon" src="logo.svg" alt="icon">
          <div class="handle"></div>
        </div>
      </div>`,t}static get observedAttributes(){return[`title`,`pressed`,`disabled`,`opened`]}attributeChangedCallback(e,t,n){if(t!==n)switch(e){case`title`:{let e=this.getAttribute(`shortcut`);this.$button.setAttribute(`title`,`${X(n)} ${e?`[${X(e)}]`:``}`)}break;case`pressed`:n?this.$overall.classList.add(`pressed`):this.$overall.classList.remove(`pressed`);break;case`opened`:n?this.$menu.classList.add(`open`):this.$menu.classList.remove(`open`);break;case`disabled`:n?this.$overall.classList.add(`disabled`):this.$overall.classList.remove(`disabled`);break;default:console.error(`unknown attribute: ${e}`)}}get title(){return this.getAttribute(`title`)}set title(e){this.setAttribute(`title`,e)}get pressed(){return this.hasAttribute(`pressed`)}set pressed(e){e?this.setAttribute(`pressed`,`true`):(this.removeAttribute(`pressed`,``),this.removeAttribute(`opened`))}get opened(){return this.hasAttribute(`opened`)}set opened(e){e?this.setAttribute(`opened`,`opened`):this.removeAttribute(`opened`)}get disabled(){return this.hasAttribute(`disabled`)}set disabled(e){e?this.setAttribute(`disabled`,`true`):this.removeAttribute(`disabled`,``)}connectedCallback(){this.activeSlot=this.shadowRoot.querySelector(`slot`).assignedElements()[0],this.$img.setAttribute(`src`,this.imgPath+`/`+this.activeSlot.getAttribute(`src`));let e=e=>{switch(e.stopPropagation(),e.target.nodeName){case`SE-FLYINGBUTTON`:this.pressed?this.setAttribute(`opened`,`opened`):(this.activeSlot.click(),this.setAttribute(`pressed`,`pressed`));break;case`SE-BUTTON`:this.$img.setAttribute(`src`,this.imgPath+`/`+e.target.getAttribute(`src`)),this.activeSlot=e.target,this.setAttribute(`pressed`,`pressed`),this.$menu.classList.remove(`open`);break;case`DIV`:if(this.opened)this.removeAttribute(`opened`);else{this.setAttribute(`opened`,`opened`);let e=this.getBoundingClientRect();this.$menu.style.top=e.top+`px`}break;default:console.error(`unkonw nodeName for:`,e.target,e.target.className)}};svgEditor.$click(this,e),svgEditor.$click(this.$handle,e)}};customElements.define(`se-flyingbutton`,st);var ct=class extends HTMLElement{constructor(){super(),this.imgPath=svgEditor.configObj.curConfig.imgPath,this.template=this.createTemplate(this.imgPath),this._shadowRoot=this.attachShadow({mode:`open`}),this._shadowRoot.append(this.template.content.cloneNode(!0)),this.$button=this._shadowRoot.querySelector(`.menu-button`),this.$overall=this._shadowRoot.querySelector(`.overall`),this.$img=this._shadowRoot.querySelector(`.menu-button img`),this.$menu=this._shadowRoot.querySelector(`.menu`),this.$handle=this._shadowRoot.querySelector(`.handle`),this.$lib=this._shadowRoot.querySelector(`.image-lib`),this.files=[],this.request=new XMLHttpRequest,this.imgPath=svgEditor.configObj.curConfig.imgPath,document.getElementById(`workarea`).addEventListener(`click`,e=>{this.$menu.classList.remove(`open`),this.$lib.classList.remove(`open-lib`)})}createTemplate(e){let t=document.createElement(`template`);return t.innerHTML=`
    <style>
    :host {
      position:relative;
    }
    .menu-button:hover, se-button:hover, .menu-item:hover
    {
      background-color: var(--icon-bg-color-hover);
    }
    img {
      border: none;
      width: 24px;
      height: 24px;
    }
    .overall.pressed .button-icon,
    .overall.pressed,
    .menu-item.pressed {
      background-color: var(--icon-bg-color-hover) !important;
    }
    .overall.pressed .menu-button {
      background-color: var(--icon-bg-color-hover) !important;
    }
    .disabled {
      opacity: 0.3;
      cursor: default;
    }
    .menu-button {
      height: 24px;
      width: 24px;
      margin: 2px 1px 4px;
      padding: 3px;
      background-color: var(--icon-bg-color);
      cursor: pointer;
      position: relative;
      border-radius: 3px;
      overflow: hidden;
    }
    .handle {
      height: 8px;
      width: 8px;
      background-image: url(${e}/handle.svg);
      position:absolute;
      bottom: 0px;
      right: 0px;
    }
    .button-icon {
    }
    .menu {
      position: fixed;
      margin-left: 34px;
      background: none !important;
      display:none;
      top: 30%;
      left: 171px;
    }
    .image-lib {
      position: fixed;
      left: 34px;
      top: 30%;
      background: #E8E8E8;
      display: none;
      flex-wrap: wrap;
      flex-direction: row;
      width: 170px;
    }
    .menu-item {
      line-height: 1em;
      padding: 0.5em;
      border: 1px solid #5a6162;
      background: #E8E8E8;
      margin-bottom: -1px;
      white-space: nowrap;
    }
    .open-lib {
      display: inline-flex;
    }
    .open {
      display: block;
    }
    .overall {
      background: none !important;
    }
    </style>
  
    <div class="overall">
      <div class="menu-button">
        <img class="button-icon" src="explorer.svg" alt="icon">
        <div class="handle"></div>
      </div>
      <div class="image-lib"">
        <se-button></se-button>
     </div>
      <div class="menu">
        <div class="menu-item">menu</div>
     </div>
    </div>`,t}static get observedAttributes(){return[`title`,`pressed`,`disabled`,`lib`,`src`]}async attributeChangedCallback(e,t,n){if(t!==n)switch(e){case`title`:{let e=this.getAttribute(`shortcut`);this.$button.setAttribute(`title`,`${n} [${e}]`)}break;case`pressed`:n?this.$overall.classList.add(`pressed`):this.$overall.classList.remove(`pressed`);break;case`disabled`:n?this.$overall.classList.add(`disabled`):this.$overall.classList.remove(`disabled`);break;case`lib`:try{let{lib:e}=await(await fetch(`${n}index.json`)).json();this.$menu.innerHTML=e.map((e,t)=>`<div data-menu="${e}" class="menu-item ${t===0?`pressed`:``} ">${e}</div>`).join(``),await this.updateLib(e[0])}catch(e){console.error(e)}break;case`src`:this.$img.setAttribute(`src`,this.imgPath+`/`+n);break;default:console.error(`unknown attribute: ${e}`)}}get title(){return this.getAttribute(`title`)}set title(e){this.setAttribute(`title`,e)}get pressed(){return this.hasAttribute(`pressed`)}set pressed(e){e?this.setAttribute(`pressed`,`true`):this.removeAttribute(`pressed`,``)}get disabled(){return this.hasAttribute(`disabled`)}set disabled(e){e?this.setAttribute(`disabled`,`true`):this.removeAttribute(`disabled`,``)}connectedCallback(){let e=e=>{switch(e.stopPropagation(),e.target.nodeName){case`SE-EXPLORERBUTTON`:this.$menu.classList.toggle(`open`),this.$lib.classList.toggle(`open-lib`);break;case`SE-BUTTON`:this.currentAction=e.target,this.$img.setAttribute(`src`,this.currentAction.getAttribute(`src`)),this.dataset.draw=this.data[this.currentAction.dataset.shape],this._shadowRoot.querySelectorAll(`.image-lib [pressed]`).forEach(e=>{e.pressed=!1}),this.currentAction.setAttribute(`pressed`,`pressed`),this.$menu.classList.remove(`open`),this.$lib.classList.remove(`open-lib`);break;case`DIV`:e.target.classList[0]===`handle`?(this.$menu.classList.toggle(`open`),this.$lib.classList.toggle(`open-lib`)):(this._shadowRoot.querySelectorAll(`.menu > .pressed`).forEach(e=>{e.classList.remove(`pressed`)}),e.target.classList.add(`pressed`),this.updateLib(e.target.dataset.menu));break;default:console.error(`unknown nodeName for:`,e.target,e.target.className)}};svgEditor.$click(this,e),svgEditor.$click(this.$menu,e),svgEditor.$click(this.$lib,e),svgEditor.$click(this.$handle,e)}async updateLib(e){let t=this.getAttribute(`lib`);try{let n=await(await fetch(`${t}${e}.json`)).json();this.data=n.data;let r=n.size??300,i=n.fill?`#333`:`none`,a=r*.05,o=[-a,-a,r+a*2,r+a*2].join(` `),s=n.fill?0:r/30;this.$lib.innerHTML=Object.entries(this.data).map(([e,t])=>`<se-button data-shape="${e}"src="data:image/svg+xml;base64,${btoa(`
        <svg xmlns="http://www.w3.org/2000/svg" width="24" height="24">
          <svg viewBox="${o}"><path fill="${i}" stroke="#f8bb00" stroke-width="${s}" d="${t}"></path></svg>
        </svg>`)}"></se-button>`).join(``)}catch(n){console.error(`could not read file:${t}${e}.json`,n)}}};customElements.define(`se-explorerbutton`,ct);var lt=document.createElement(`template`);lt.innerHTML=`
  <style>
  input{
    border:unset;
    background-color:var(--input-color);
    min-width:unset;
    width:40px;
    height:23px;
    padding:1px 2px;
    border:2px;
    font: inherit;
    margin: 2px 1px 0px 2px;
    box-sizing:border-box;
    text-align: center;
    border-radius: 3px 0px 0px 3px;
  }
  #tool-wrapper{
    height:20px;
    display:flex;
    align-items:center;
  }
  #icon{
    margin-bottom:1px
  }
  #spinner{
    display:flex;
    flex-direction:column;
  }
  #spinner > div {
    height: 11px;
    width: 7px;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 7px;
    border-left:solid 1px transparent;
    border-right:solid 1px transparent;
    background-color:var(--input-color);
  }
  #arrow-up{
    height:9px;
    margin-top: 2px;
    margin-bottom: 1px;
  }
  #arrow-up, #arrow-down {
    user-select: none;
  }
  @keyframes hover-arrows {
    from {
      background: transparent;
      color: var(--icon-bg-color-hover);
    }

    to {
      background: var(--icon-bg-color-hover);
      color: var(--orange-color);
    }
  }
  #arrow-up:hover, #arrow-down:hover {
    animation: hover-arrows 0.2s forwards;
  }
  #down{
    width:18px;
    height:23px;
    display: flex;
    align-items: center;
    justify-content: center;
    background-color:var(--input-color);
    border-radius: 0px 3px 3px 0px;
    margin: 2px 5px 0px 1px;
  }
  #down > img {
    margin-top: 2px;
  }
  #options-container {
    position:fixed
    display:flex;
    flex-direction:column;
    background-color:var(--icon-bg-color);
    border:solid 1px white;
    box-shadow:0 0px 10px rgb(0 0 0 / 50%);
  }
  ::slotted(*) {
    margin:2px;
    padding:3px;
    color:white;
  }
  ::slotted(*:hover) {
    background-color: rgb(43, 60, 69);
  }
  </style>
  <div id="tool-wrapper">
    <img id="icon" alt="icon" width="18" height="18"/>
    <input/>
    <div id="spinner">
      <div id="arrow-up">▲</div>
      <div id="arrow-down">▼</div>
    </div>
    <div id="down">
      <img width="16" height="8" src="arrow_down.svg" alt="Zoom dropdown"/>
    </div>
  </div>
  <div id="options-container" style="display:none">
    <slot></slot>
  </div>
`;var ut=class extends HTMLElement{constructor(){super(),this.handleMouseDown=this.handleMouseDown.bind(this),this.handleMouseUp=this.handleMouseUp.bind(this),this.handleKeyDown=this.handleKeyDown.bind(this),this.initPopup=this.initPopup.bind(this),this.handleInput=this.handleInput.bind(this),this._shadowRoot=this.attachShadow({mode:`open`}),this._shadowRoot.append(lt.content.cloneNode(!0)),this.slotElement=this._shadowRoot.querySelector(`slot`),this.slotElement.addEventListener(`slotchange`,this.handleOptionsChange.bind(this)),this.inputElement=this._shadowRoot.querySelector(`input`),this.inputElement.addEventListener(`click`,this.handleClick.bind(this)),this.inputElement.addEventListener(`change`,this.handleInput),this.inputElement.addEventListener(`keydown`,this.handleKeyDown),this.clickArea=this._shadowRoot.querySelector(`#down`),this.clickArea.addEventListener(`click`,this.handleClick.bind(this)),this.imgPath=svgEditor.configObj.curConfig.imgPath,this.downImageElement=this.clickArea.querySelector(`img`),this.downImageElement.setAttribute(`src`,this.imgPath+`/`+this.downImageElement.getAttribute(`src`)),this.imageElement=this._shadowRoot.querySelector(`img`),this.imageElement.setAttribute(`src`,this.imgPath+`/`+this.getAttribute(`src`)),this.arrowUp=this._shadowRoot.querySelector(`#arrow-up`),this.arrowUp.addEventListener(`click`,this.increment.bind(this)),this.arrowUp.addEventListener(`mousedown`,e=>this.handleMouseDown(`up`,!0)),this.arrowUp.addEventListener(`mouseleave`,e=>this.handleMouseUp(`up`)),this.arrowUp.addEventListener(`mouseup`,e=>this.handleMouseUp(`up`)),this.arrowDown=this._shadowRoot.querySelector(`#arrow-down`),this.arrowDown.addEventListener(`click`,this.decrement.bind(this)),this.arrowDown.addEventListener(`mousedown`,e=>this.handleMouseDown(`down`,!0)),this.arrowDown.addEventListener(`mouseleave`,e=>this.handleMouseUp(`down`)),this.arrowDown.addEventListener(`mouseup`,e=>this.handleMouseUp(`down`)),this.optionsContainer=this._shadowRoot.querySelector(`#options-container`),document.addEventListener(`click`,e=>this.handleClose(e)),this.changedTimeout=null}static get observedAttributes(){return[`value`]}get value(){return this.getAttribute(`value`)}set value(e){this.setAttribute(`value`,e)}attributeChangedCallback(e,t,n){t===n?e===`value`&&parseInt(this.inputElement.value)!==n&&(this.inputElement.value=n):e===`value`&&(this.inputElement.value=n,this.dispatchEvent(new CustomEvent(`change`,{detail:{value:n}})))}handleOptionsChange(){this.slotElement.assignedElements().length>0&&(this.options=this.slotElement.assignedElements(),this.selectedValue=this.options[0].textContent,this.initPopup(),this.options.forEach(e=>{e.addEventListener(`click`,e=>this.handleSelect(e))}))}handleClick(){this.optionsContainer.style.display=`flex`,this.inputElement.select(),this.initPopup()}handleSelect(e){this.value=e.target.getAttribute(`value`),this.title=e.target.getAttribute(`text`)}initPopup(){let e=this.getBoundingClientRect(),t=this.optionsContainer.getBoundingClientRect(),n=e.top-t.height,r=e.left;this.optionsContainer.style.position=`fixed`,this.optionsContainer.style.top=`${n}px`,this.optionsContainer.style.left=`${r}px`}handleClose(e){e.target!==this&&(this.optionsContainer.style.display=`none`,this.inputElement.blur())}handleInput(){this.changedTimeout&&clearTimeout(this.changedTimeout),this.changedTimeout=setTimeout(this.triggerInputChanged.bind(this),500)}triggerInputChanged(){let e=this.inputElement.value;this.value=e}increment(){this.value=parseInt(this.value)+10}decrement(){this.value=this.value-10<=0?10:parseInt(this.value)-10}handleMouseDown(e,t){e===`up`?(this.incrementHold=!0,!t&&this.increment(),setTimeout(()=>{this.incrementHold&&this.handleMouseDown(e,!1)},t?500:50)):e===`down`&&(this.decrementHold=!0,!t&&this.decrement(),setTimeout(()=>{this.decrementHold&&this.handleMouseDown(e,!1)},t?500:50))}handleMouseUp(e){e===`up`?this.incrementHold=!1:this.decrementHold=!1}handleKeyDown(e){e.key===`ArrowUp`?this.increment():e.key===`ArrowDown`&&this.decrement()}};customElements.define(`se-zoom`,ut);var dt=class extends oe{};customElements.define(`elix-input`,dt);var ft=document.createElement(`template`);ft.innerHTML=`
  <style>
  div {
    height: 24px;
    margin: 5px 1px;
    padding: 3px;
  }
  img {
    top: 2px;
    left: 4px;
    position: relative;
  }
  span {
    bottom: 1px;
    right: -4px;
    position: relative;
    margin-right: 4px;
    color: #fff;
  }
  elix-input {
    background-color: var(--input-color);
    border-radius: 3px;
    height: 24px;
  }
  </style>
  <div>
  <img alt="icon" width="12" height="12" />
  <span id="label">label</span>
  <elix-input></elix-input>
  </div>
`;var pt=class extends HTMLElement{constructor(){super(),this._shadowRoot=this.attachShadow({mode:`open`}),this._shadowRoot.append(ft.content.cloneNode(!0)),this.$div=this._shadowRoot.querySelector(`div`),this.$img=this._shadowRoot.querySelector(`img`),this.$label=this.shadowRoot.getElementById(`label`),this.$event=new CustomEvent(`change`),this.$input=this._shadowRoot.querySelector(`elix-input`)}static get observedAttributes(){return[`value`,`label`,`src`,`size`,`title`]}attributeChangedCallback(e,t,n){if(t!==n)switch(e){case`title`:this.$div.setAttribute(`title`,`${X(n)}`);break;case`src`:this.$img.setAttribute(`src`,n),this.$label.remove();break;case`size`:this.$input.setAttribute(`size`,n);break;case`label`:this.$label.textContent=X(n),this.$img.remove();break;case`value`:this.$input.value=n;break;default:console.error(`unknown attribute: ${e}`)}}get title(){return this.getAttribute(`title`)}set title(e){this.setAttribute(`title`,e)}get label(){return this.getAttribute(`label`)}set label(e){this.setAttribute(`label`,e)}get value(){return this.$input.value}set value(e){this.$input.value=e}get src(){return this.getAttribute(`src`)}set src(e){this.setAttribute(`src`,e)}get size(){return this.getAttribute(`size`)}set size(e){this.setAttribute(`size`,e)}connectedCallback(){this.$input.addEventListener(`change`,e=>{e.preventDefault(),this.value=e.target.value,this.dispatchEvent(this.$event)}),this.$input.addEventListener(`keyup`,e=>{e.preventDefault(),this.value=e.target.value,this.dispatchEvent(this.$event)})}};customElements.define(`se-input`,pt);var mt=document.createElement(`template`);mt.innerHTML=`
  <style>
  div {
    height: 24px;
    margin: 5px 1px;
    padding: 3px;
  }
  div.imginside {
    width: var(--global-se-spin-input-width);
  }
  img {
    position: relative;
    right: -4px;
    top: 2px;
  }
  span {
    bottom: -0.5em;
    right: -4px;
    position: relative;
    margin-left: -4px;
    margin-right: 1px;
    color: #fff;
  }
  elix-number-spin-box {
    background-color: var(--input-color);
    border-radius: 3px;
    height: 20px;
    margin-top: 1px;
    vertical-align: top;
  }
  elix-number-spin-box::part(spin-button) {
    padding: 0px;
  }
  elix-number-spin-box::part(input) {
    width: 3em;
  }
  elix-number-spin-box{
    width: 54px;
    height: 24px;
  }
  </style>
  <div>
  <img alt="icon" width="24" height="24" aria-labelledby="label" />
  <span id="label">label</span>
  <elix-number-spin-box min="1" step="1"></elix-number-spin-box>
  </div>
`;var ht=class extends HTMLElement{constructor(){super(),this._shadowRoot=this.attachShadow({mode:`open`}),this._shadowRoot.append(mt.content.cloneNode(!0)),this.$div=this._shadowRoot.querySelector(`div`),this.$img=this._shadowRoot.querySelector(`img`),this.$label=this._shadowRoot.getElementById(`label`),this.$input=this._shadowRoot.querySelector(`elix-number-spin-box`),this.imgPath=svgEditor.configObj.curConfig.imgPath,this.committedValue=this.$input.value,this.manualEdit=!1,this.inputEventsConnected=!1}#e(e){let t=String(e).trim();if(t===``)return!1;let n=Number(t);if(!Number.isFinite(n))return!1;let r=this.getAttribute(`min`),i=this.getAttribute(`max`);return(r===null||n>=Number(r))&&(i===null||n<=Number(i))}#t(){this.dispatchEvent(new CustomEvent(`change`))}#n(e){this.#e(e)?(this.value=e,this.committedValue=String(this.value),this.manualEdit=!1,this.#t()):this.#r()}#r(){this.manualEdit=!1,this.value=this.committedValue}#i(){if(!this.isConnected||this.inputEventsConnected)return;let e=this.$input.shadowRoot;e&&(this.inputEventsConnected=!0,e.addEventListener(`focus`,e=>{let t=e.target;t?.id===`input`&&(this.committedValue=String(this.value),t.select())},!0),e.addEventListener(`input`,e=>{e.target?.id===`input`&&(this.manualEdit=!0)}),e.addEventListener(`keydown`,e=>{let t=e.target;t?.id===`input`&&(e.key===`Enter`?(e.preventDefault(),this.#n(t.value)):e.key===`Escape`?(e.preventDefault(),this.#r()):(e.key===`ArrowUp`||e.key===`ArrowDown`)&&(this.manualEdit=!1))}),e.addEventListener(`blur`,e=>{let t=e.target;t?.id===`input`&&this.manualEdit&&this.#n(t.value)},!0),e.addEventListener(`mousedown`,e=>{(e.target?.id===`upButton`||e.target?.id===`downButton`)&&(this.manualEdit=!1)},{capture:!0}),this.$input.addEventListener(`change`,e=>{e.preventDefault(),!this.manualEdit&&(this.value=e.target.value,this.committedValue=String(this.value),this.#t())}))}static get observedAttributes(){return[`value`,`label`,`src`,`size`,`min`,`max`,`step`,`title`]}attributeChangedCallback(e,t,n){if(t!==n)switch(e){case`title`:{let e=this.getAttribute(`shortcut`);this.$div.setAttribute(`title`,`${X(n)} ${e?`[${X(e)}]`:``}`)}break;case`src`:this.$img.setAttribute(`src`,this.imgPath+`/`+n),this.$label.remove(),this.$div.classList.add(`imginside`);break;case`size`:this.$input.shadowRoot.getElementById(`input`).size=n,this.$input.shadowRoot.getElementById(`input`).style.width=`unset`;break;case`step`:this.$input.setAttribute(`step`,n);break;case`min`:this.$input.setAttribute(`min`,n);break;case`max`:this.$input.setAttribute(`max`,n);break;case`label`:this.$label.textContent=X(n),this.$img.remove();break;case`value`:this.$input.value=n,this.manualEdit||(this.committedValue=String(n));break;default:console.error(`unknown attribute: ${e}`)}}get title(){return this.getAttribute(`title`)}set title(e){this.setAttribute(`title`,e)}get label(){return this.getAttribute(`label`)}set label(e){this.setAttribute(`label`,e)}get value(){return this.$input.value}set value(e){this.$input.value=e,this.manualEdit||(this.committedValue=String(e))}get src(){return this.getAttribute(`src`)}set src(e){this.setAttribute(`src`,e)}get size(){return this.getAttribute(`size`)}set size(e){this.setAttribute(`size`,e)}connectedCallback(){queueMicrotask(()=>this.#i())}};customElements.define(`se-spin-input`,ht);var gt=`none.#000000.#3f3f3f.#7f7f7f.#bfbfbf.#ffffff.#ff0000.#ff7f00.#ffff00.#7fff00.#00ff00.#00ff7f.#00ffff.#007fff.#0000ff.#7f00ff.#ff00ff.#ff007f.#7f0000.#7f3f00.#7f7f00.#3f7f00.#007f00.#007f3f.#007f7f.#003f7f.#00007f.#3f007f.#7f007f.#7f003f.#ffaaaa.#ffd4aa.#ffffaa.#d4ffaa.#aaffaa.#aaffd4.#aaffff.#aad4ff.#aaaaff.#d4aaff.#ffaaff.#ffaad4`.split(`.`),_t=document.createElement(`template`);_t.innerHTML=`
  <style>
  .square {
    height: 15px;
    width: 15px;
    float: left;
  }
  #palette_holder {
    overflow: hidden;
    padding: 4px;
    background: #f0f0f0;
    border-radius: 3px;
    z-index: 2;
  }
  
  #js-se-palette {
    float: left;
    min-width: 30px;
    height: 15px;
    overflow: hidden;
  }
  
  div.palette_item {
    height: 15px;
    width: 15px;
    float: left;
  }
  
  div.palette_item:first-child {
    background: white;
  }

  .palette_expand_btn {
    background: none;
    border: none;
    width: 14px;
    height: 14px;
    font-size: 12px;
    cursor: pointer;
    user-select:none;
  }

  #palette_popup {
    padding: 4px;
    margin-left: 24px;
    background: white;
    min-width: 180px;
    max-width: 360px;
    min-height: 14px;
    flex-wrap: wrap;
    border-radius: 4px;

    position: absolute;
    bottom: 36px;
    right: 30px;
  }
  
  </style>
  <div id="palette_holder" title="">
    <div id="js-se-palette">
    </div>
  </div>
  <button class="palette_expand_btn" title="Show whole palette">▼</button>
  <!-- hidden div -->
  <div id="palette_popup" style="display:none"/>
`;var vt=class extends HTMLElement{constructor(){super(),this._shadowRoot=this.attachShadow({mode:`open`}),this._shadowRoot.append(_t.content.cloneNode(!0)),this.$strip=this._shadowRoot.querySelector(`#js-se-palette`),this.expand_btn=this._shadowRoot.querySelector(`button.palette_expand_btn`),this.popUp=this._shadowRoot.getElementById(`palette_popup`),svgEditor.$click(this.expand_btn,e=>{e.stopPropagation();let{display:t}=this.popUp.style;t===`none`?this.showPopUp():this.hidePopUp()}),svgEditor.svgCanvas.container.addEventListener(`click`,()=>this.hidePopUp()),gt.forEach(e=>{let t=document.createElement(`div`);if(t.classList.add(`square`),e===`none`){let e=document.createElement(`img`);e.src=`data:image/svg+xml;charset=utf-8;base64,PHN2ZyB2aWV3Qm94PSIwIDAgMjQgMjQiIHhtbG5zPSJodHRwOi8vd3d3LnczLm9yZy8yMDAwL3N2ZyIgd2lkdGg9IjI0IiBoZWlnaHQ9IjI0IiB4bWxuczp4bGluaz0iaHR0cDovL3d3dy53My5vcmcvMTk5OS94bGluayIgY2xhc3M9InN2Z19pY29uIj48c3ZnIHhtbG5zOnhsaW5rPSJodHRwOi8vd3d3LnczLm9yZy8xOTk5L3hsaW5rIiB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI+CiAgICA8bGluZSBmaWxsPSJub25lIiBzdHJva2U9IiNkNDAwMDAiIGlkPSJzdmdfOTAiIHkyPSIyNCIgeDI9IjI0IiB5MT0iMCIgeDE9IjAiLz4KICAgIDxsaW5lIGlkPSJzdmdfOTIiIGZpbGw9Im5vbmUiIHN0cm9rZT0iI2Q0MDAwMCIgeTI9IjI0IiB4Mj0iMCIgeTE9IjAiIHgxPSIyNCIvPgogIDwvc3ZnPjwvc3ZnPg==`,e.style.width=`15px`,e.style.height=`15px`,e.alt=`No color`,t.append(e)}else t.style.backgroundColor=e;t.dataset.rgb=e;let n=e=>{e.preventDefault();let n=e.shiftKey||e.button===2?`stroke`:`fill`,r=t.dataset.rgb;(r===`none`||r===`transparent`||r===`initial`)&&(r=`none`);let i=new CustomEvent(`change`,{detail:{picker:n,color:r},bubbles:!1});this.dispatchEvent(i)};svgEditor.$click(t,n),this.$strip.append(t);let r=t.cloneNode(!0);svgEditor.$click(r,n),this.popUp.append(r)})}init(e){this.setAttribute(`ui-palette_info`,e.t(`ui.palette_info`))}static get observedAttributes(){return[`ui-palette_info`]}attributeChangedCallback(e,t,n){let r;e===`ui-palette_info`&&(r=this._shadowRoot.querySelector(`#palette_holder`),r.setAttribute(`title`,n))}connectedCallback(){}showPopUp(){this.popUp.style.display=`flex`,this.expand_btn.textContent=`▲`,this.expand_btn.setAttribute(`title`,`Hide palette window`)}hidePopUp(){this.popUp.style.display=`none`,this.expand_btn.textContent=`▼`,this.expand_btn.setAttribute(`title`,`Show palette window`)}};customElements.define(`se-palette`,vt);function yt(e){return class extends e{constructor(){super();let e=this;!this[C]&&e.attachInternals&&(this[C]=e.attachInternals())}attributeChangedCallback(e,t,n){if(e===`current`){let t=de(e,n);this.current!==t&&(this.current=t)}else super.attributeChangedCallback(e,t,n)}get[s](){return Object.assign(super[s]||{},{current:!1})}[l](e){if(super[l](e),e.current){let{current:e}=this[O];a(this,`current`,e)}}[p](e){if(super[p]&&super[p](e),e.current){let{current:e}=this[O],t=new CustomEvent(`currentchange`,{bubbles:!0,detail:{current:e}});this.dispatchEvent(t)}}get current(){return this[O].current}set current(e){this[D]({current:e})}}}function bt(e){return class extends e{constructor(){super();let e=this;!this[C]&&e.attachInternals&&(this[C]=e.attachInternals())}get[s](){return Object.assign(super[s]||{},{selected:!1})}[l](e){if(super[l](e),e.selected){let{selected:e}=this[O];a(this,`selected`,e)}}[p](e){if(super[p]&&super[p](e),e.selected){let{selected:e}=this[O],t=new CustomEvent(`selectedchange`,{bubbles:!0,detail:{selected:e}});this.dispatchEvent(t)}}get selected(){return this[O].selected}set selected(e){this[D]({selected:e})}}}var xt=class extends yt(ie(bt(z))){},St=class extends xt{get[k](){return ce.html`
      <style>
        :host {
          font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Oxygen, Ubuntu, Cantarell, 'Open Sans', 'Helvetica Neue', sans-serif;
          font-size: 10pt;
          white-space: nowrap;
        }

        :host([disabled]) {
          opacity: 0.5;
        }

        #checkmark {
          height: 1em;
          visibility: hidden;
          width: 1em;
        }

        :host([selected]) #checkmark {
          visibility: visible;
        }
      </style>
      <svg id="checkmark" xmlns="http://www.w3.org/2000/svg" viewBox="4 6 18 12">
        <path d="M0 0h24v24H0V0z" fill="none"/>
        <path d="M9 16.17L4.83 12l-1.42 1.41L9 19 21 7l-1.41-1.41L9 16.17z"/>
      </svg>
      <slot></slot>
    `}},Ct=class extends St{};customElements.define(`elix-menu-item`,Ct);var wt={a:`link`,article:`region`,button:`button`,h1:`sectionhead`,h2:`sectionhead`,h3:`sectionhead`,h4:`sectionhead`,h5:`sectionhead`,h6:`sectionhead`,hr:`sectionhead`,iframe:`region`,link:`link`,menu:`menu`,ol:`list`,option:`option`,output:`liveregion`,progress:`progressbar`,select:`select`,table:`table`,td:`td`,textarea:`textbox`,th:`th`,ul:`list`};function Tt(e){class t extends e{get[s](){let e=super[s];return Object.assign(e,{itemRole:e.itemRole||`menuitem`,role:e.role||`menu`})}get itemRole(){return this[O].itemRole}set itemRole(e){this[D]({itemRole:e})}[l](e){super[l]&&super[l](e);let t=this[O].items;if((e.items||e.itemRole)&&t){let{itemRole:e}=this[O];t.forEach(t=>{e===wt[t.localName]?t.removeAttribute(`role`):t.setAttribute(`role`,e)})}if(e.role){let{role:e}=this[O];this.setAttribute(`role`,e)}}get role(){return super.role}set role(e){super.role=e,this[F]||this[D]({role:e})}}return t}function Et(e){class t extends e{attributeChangedCallback(e,t,n){if(e===`current-index`)this.currentIndex=Number(n);else if(e===`current-item-required`){let t=de(e,n);this.currentItemRequired!==t&&(this.currentItemRequired=t)}else if(e===`cursor-operations-wrap`){let t=de(e,n);this.cursorOperationsWrap!==t&&(this.cursorOperationsWrap=t)}else super.attributeChangedCallback(e,t,n)}get currentIndex(){let{items:e,currentIndex:t}=this[O];return e&&e.length>0?t:-1}set currentIndex(e){isNaN(e)||this[D]({currentIndex:e})}get currentItem(){let{items:e,currentIndex:t}=this[O];return e&&e[t]}set currentItem(e){let{items:t}=this[O];if(!t)return;let n=t.indexOf(e);this[D]({currentIndex:n})}get currentItemRequired(){return this[O].currentItemRequired}set currentItemRequired(e){this[D]({currentItemRequired:e})}get cursorOperationsWrap(){return this[O].cursorOperationsWrap}set cursorOperationsWrap(e){this[D]({cursorOperationsWrap:e})}goFirst(){return super.goFirst&&super.goFirst(),this[A]()}goLast(){return super.goLast&&super.goLast(),this[h]()}goNext(){return super.goNext&&super.goNext(),this[v]()}goPrevious(){return super.goPrevious&&super.goPrevious(),this[c]()}[p](e){if(super[p]&&super[p](e),e.currentIndex&&this[T]){let{currentIndex:e}=this[O],t=new CustomEvent(`currentindexchange`,{bubbles:!0,detail:{currentIndex:e}});this.dispatchEvent(t)}}}return t}function Dt(e){let t=e[E],n=t&&t.querySelector(`slot:not([name])`);return n&&n.parentNode instanceof Element&&kt(n.parentNode)||e}function Ot(e){let t=getComputedStyle(e),n=t.overflowX,r=t.overflowY;return n===`scroll`||n===`auto`||r===`scroll`||r===`auto`}function kt(e){for(let t of x(e))if(t instanceof HTMLElement&&Ot(t))return t;return null}function At(e){class t extends e{[p](e){super[p]&&super[p](e),e.currentItem&&this.scrollCurrentItemIntoView()}scrollCurrentItemIntoView(){super.scrollCurrentItemIntoView&&super.scrollCurrentItemIntoView();let{currentItem:e,items:t}=this[O];if(!e||!t)return;let n=this[f].getBoundingClientRect(),r=e.getBoundingClientRect(),i=r.bottom-n.bottom,a=r.left-n.left,o=r.right-n.right,s=r.top-n.top,c=this[O].orientation||`both`;(c===`horizontal`||c===`both`)&&(o>0?this[f].scrollLeft+=o:a<0&&(this[f].scrollLeft+=Math.ceil(a))),(c===`vertical`||c===`both`)&&(i>0?this[f].scrollTop+=i:s<0&&(this[f].scrollTop+=Math.ceil(s)))}get[f](){let e=super[f],t=this;return e||Dt(t)}}return t}function jt(e){class t extends e{get[s](){return Object.assign(super[s]||{},{canGoDown:null,canGoLeft:null,canGoRight:null,canGoUp:null})}[j](){return super[j]&&super[j](),this[v]()}[r](){return super[r]&&super[r](),this[h]()}[g](){return super[g]&&super[g](),this[O]&&this[O].rightToLeft?this[v]():this[c]()}[d](){return super[d]&&super[d](),this[O]&&this[O].rightToLeft?this[c]():this[v]()}[m](){return super[m]&&super[m](),this[A]()}[U](){return super[U]&&super[U](),this[c]()}[y](e,t){let n=super[y]?super[y](e,t):{};if(t.canGoNext||t.canGoPrevious||t.languageDirection||t.orientation||t.rightToLeft){let{canGoNext:t,canGoPrevious:r,orientation:i,rightToLeft:a}=e,o=i===`horizontal`||i===`both`,s=i===`vertical`||i===`both`;Object.assign(n,{canGoDown:s&&t,canGoLeft:o?a?t:r:!1,canGoRight:o?a?r:t:!1,canGoUp:s&&r})}return n}}return t}function Mt(e){class t extends e{get items(){return this[O]?this[O].items:null}[p](e){if(super[p]&&super[p](e),!this[o]&&e.items&&this[T]){let e=new CustomEvent(`itemschange`,{bubbles:!0});this.dispatchEvent(e)}}}return t}function Nt(e){class t extends e{[S](e,t={}){let n=t.direction===void 0?1:t.direction,r=t.index===void 0?e.currentIndex:t.index,i=t.wrap===void 0?e.cursorOperationsWrap:t.wrap,{items:a}=e,o=a?a.length:0;if(o===0)return-1;if(i){let t=(r%o+o)%o,i=((t-n)%o+o)%o;for(;t!==i;){if(!e.availableItemFlags||e.availableItemFlags[t])return t;t=((t+n)%o+o)%o}}else for(let t=r;t>=0&&t<o;t+=n)if(!e.availableItemFlags||e.availableItemFlags[t])return t;return-1}get[s](){return Object.assign(super[s]||{},{currentIndex:-1,desiredCurrentIndex:null,currentItem:null,currentItemRequired:!1,cursorOperationsWrap:!1})}[A](){return super[A]&&super[A](),Pt(this,0,1)}[h](){return super[h]&&super[h](),Pt(this,this[O].items.length-1,-1)}[v](){super[v]&&super[v]();let{currentIndex:e,items:t}=this[O],n=e<0&&t?0:e+1;return Pt(this,n,1)}[c](){super[c]&&super[c]();let{currentIndex:e,items:t}=this[O],n=e<0&&t?t.length-1:e-1;return Pt(this,n,-1)}[y](e,t){let n=super[y]?super[y](e,t):{};if(t.availableItemFlags||t.items||t.currentIndex||t.currentItemRequired){let{currentIndex:r,desiredCurrentIndex:i,currentItem:a,currentItemRequired:o,items:s}=e,c=s?s.length:0,l=i;if(t.items&&!t.currentIndex&&a&&c>0&&s[r]!==a){let e=s.indexOf(a);e>=0&&(l=e)}else t.currentIndex&&(r<0&&a!==null||r>=0&&(c===0||s[r]!==a)||i===null)&&(l=r);o&&l<0&&(l=0);let u;l<0?(l=-1,u=-1):c===0?u=-1:(u=Math.max(Math.min(c-1,l),0),u=this[S](e,{direction:1,index:u,wrap:!1}),u<0&&(u=this[S](e,{direction:-1,index:u-1,wrap:!1})));let d=s&&s[u]||null;Object.assign(n,{currentIndex:u,desiredCurrentIndex:l,currentItem:d})}return n}}return t}function Pt(e,t,n){let r=e[S](e[O],{direction:n,index:t});if(r<0)return!1;let i=e[O].currentIndex!==r;return i&&e[D]({currentIndex:r}),i}var Ft=[`applet`,`basefont`,`embed`,`font`,`frame`,`frameset`,`isindex`,`keygen`,`link`,`multicol`,`nextid`,`noscript`,`object`,`param`,`script`,`style`,`template`,`noembed`];function It(e){return e.getAttribute(`aria-label`)||e.getAttribute(`alt`)||e.innerText||e.textContent||``}function Lt(e){return e instanceof Element&&(!e.localName||Ft.indexOf(e.localName)<0)}function Rt(e){class t extends e{get[s](){return Object.assign(super[s]||{},{texts:null})}[_](e){return super[_]?super[_](e):It(e)}[y](e,t){let n=super[y]?super[y](e,t):{};if(t.items){let{items:t}=e,r=zt(t,this[_]);r&&(Object.freeze(r),Object.assign(n,{texts:r}))}return n}}return t}function zt(e,t){return e?Array.from(e,e=>t(e)):null}function Bt(e){class t extends e{[u](e){let t=!1;if(this.orientation!==`horizontal`)switch(e.key){case`PageDown`:t=this.pageDown();break;case`PageUp`:t=this.pageUp()}return t||super[u]&&super[u](e)}get orientation(){return super.orientation||this[O]&&this[O].orientation||`both`}pageDown(){return super.pageDown&&super.pageDown(),Ht(this,!0)}pageUp(){return super.pageUp&&super.pageUp(),Ht(this,!1)}get[f](){let e=this;return super[f]||Dt(e)}}return t}function Vt(e,t,n){let r=e[O].items,i=n?0:r.length-1,a=n?r.length:0,o=n?1:-1,s,c=null,l,{availableItemFlags:u}=e[O];for(s=i;s!==a;s+=o)if((!u||u[s])&&(l=r[s].getBoundingClientRect(),l.top<=t&&t<=l.bottom)){c=r[s];break}if(!c||!l)return null;let d=getComputedStyle(c),f=d.paddingTop?parseFloat(d.paddingTop):0,p=d.paddingBottom?parseFloat(d.paddingBottom):0,m=l.top+f,h=m+c.clientHeight-f-p;return n&&m<=t||!n&&h>=t?s:s-o}function Ht(e,t){let n=e[O].items,r=e[O].currentIndex,i=e[f].getBoundingClientRect(),a=Vt(e,t?i.bottom:i.top,t),o;if(a&&r===a){let i=n[r].getBoundingClientRect(),a=e[f].clientHeight;o=Vt(e,t?i.bottom+a:i.top-a,t)}else o=a;if(!o){let r=t?n.length-1:0;o=e[S]?e[S](e[O],{direction:t?-1:1,index:r}):r}let s=o!==r;if(s){let t=e[T];e[T]=!0,e[D]({currentIndex:o}),e[T]=t}return s}var Ut=1e3,Wt=Symbol(`typedPrefix`),Gt=Symbol(`prefixTimeout`);function Kt(e){class t extends e{constructor(){super(),Xt(this)}[b](e){if(super[b]&&super[b](e),e==null||e.length===0)return!1;let t=e.toLowerCase(),n=this[O].texts.findIndex(n=>n.substr(0,e.length).toLowerCase()===t);if(n>=0){let e=this[O].currentIndex;return this[D]({currentIndex:n}),this[O].currentIndex!==e}return!1}[u](e){let t;switch(e.key){case`Backspace`:qt(this),t=!0;break;case`Escape`:Xt(this);break;default:e.ctrlKey||e.metaKey||e.altKey||e.key.length!==1||Jt(this,e.key)}return t||super[u]&&super[u](e)}}return t}function qt(e){let t=e,n=t[Wt]?t[Wt].length:0;n>0&&(t[Wt]=t[Wt].substr(0,n-1)),e[b](t[Wt]),Zt(e)}function Jt(e,t){let n=e;n[Wt]=(n[Wt]||``)+t,e[b](n[Wt]),Zt(e)}function Yt(e){let t=e;t[Gt]&&(clearTimeout(t[Gt]),t[Gt]=!1)}function Xt(e){e[Wt]=``,Yt(e)}function Zt(e){Yt(e),e[Gt]=setTimeout(()=>{Xt(e)},Ut)}function Qt(e){return class extends e{connectedCallback(){let e=this,t=getComputedStyle(e).direction===`rtl`;this[D]({rightToLeft:t}),super.connectedCallback()}}}function $t(e){return class extends e{get[s](){return Object.assign(super[s]||{},{items:null})}[y](e,t){let n=super[y]?super[y](e,t):{};if(t.content){let t=e.content,r=t?Array.prototype.filter.call(t,e=>Lt(e)):null;r&&Object.freeze(r),Object.assign(n,{items:r})}return n}}}function en(e){return $t(re(e))}function tn(e){return class extends e{constructor(){super(),this.addEventListener(`mousedown`,e=>{e.button===0&&(this[T]=!0,this[n](e),this[T]=!1)})}[l](e){super[l]&&super[l](e),this[o]&&Object.assign(this.style,{touchAction:`manipulation`,mozUserSelect:`none`,msUserSelect:`none`,webkitUserSelect:`none`,userSelect:`none`})}[n](e){let t=e.composedPath?e.composedPath()[0]:e.target,{items:n,currentItemRequired:r}=this[O];if(n&&t instanceof Node){let i=ne(n,t),a=i>=0?n[i]:null;(a&&!a.disabled||!a&&!r)&&(this[D]({currentIndex:i}),e.stopPropagation())}}}}var nn=Tt(Et(At(ae(jt(Mt(Nt(Rt(B(le(Bt(Kt(Qt(en(tn(z))))))))))))))),rn=class extends nn{get[s](){return Object.assign(super[s],{availableItemFlags:null,handleBubblingDirectionKeys:!0,highlightCurrentItem:!0,orientation:`vertical`,currentItemFocused:!1})}async flashCurrentItem(){let e=this[O].focusVisible,t=matchMedia(`(pointer: fine)`).matches;(e||t)&&(this[D]({highlightCurrentItem:!1}),await new Promise(e=>setTimeout(e,75)),this[D]({highlightCurrentItem:!0}),await new Promise(e=>setTimeout(e,75)))}[l](e){super[l](e),this[o]&&(this.addEventListener(`disabledchange`,e=>{this[T]=!0;let t=e.target,{items:n}=this[O],r=n===null?-1:n.indexOf(t);if(r>=0){let e=this[O].availableItemFlags.slice();e[r]=!t.disabled,this[D]({availableItemFlags:e})}this[T]=!1}),`PointerEvent`in window?this.addEventListener(`pointerdown`,e=>this[n](e)):this.addEventListener(`touchstart`,e=>this[n](e)),this.removeAttribute(`tabindex`));let{currentIndex:t,items:r}=this[O];if((e.items||e.currentIndex||e.highlightCurrentItem)&&r){let{highlightCurrentItem:e}=this[O];r.forEach((n,r)=>{n.toggleAttribute(`current`,e&&r===t)})}(e.items||e.currentIndex||e.currentItemFocused||e.focusVisible)&&r&&r.forEach((e,n)=>{let r=n===t,i=t<0&&n===0;this[O].currentItemFocused?r||i||e.removeAttribute(`tabindex`):(r||i)&&(e.tabIndex=0)})}[p](e){if(super[p](e),!this[o]&&e.currentIndex&&!this[O].currentItemFocused){let{currentItem:e}=this[O];(e instanceof HTMLElement?e:this).focus(),this[D]({currentItemFocused:!0})}}get[f](){return this[i].content}[y](e,t){let n=super[y](e,t);if(t.currentIndex&&Object.assign(n,{currentItemFocused:!1}),t.items){let{items:t}=e,r=t===null?null:t.map(e=>!e.disabled);Object.assign(n,{availableItemFlags:r})}return n}get[k](){return ce.html`
      <style>
        :host {
          box-sizing: border-box;
          cursor: default;
          display: inline-flex;
          -webkit-tap-highlight-color: transparent;
          touch-action: manipulation;
        }

        #content {
          display: flex;
          flex: 1;
          flex-direction: column;
          max-height: 100%;
          overflow-x: hidden;
          overflow-y: auto;
          -webkit-overflow-scrolling: touch; /* for momentum scrolling */
        }
        
        ::slotted(*) {
          flex-shrink: 0;
          outline: none;
          touch-action: manipulation;
        }

        ::slotted(option) {
          font: inherit;
          min-height: inherit;
        }
      </style>
      <div id="content" role="none">
        <slot></slot>
      </div>
    `}},an=Symbol(`documentMouseupListener`);function on(e){class t extends e{connectedCallback(){super.connectedCallback(),cn(this)}get[s](){return Object.assign(super[s]||{},{dragSelect:!0})}disconnectedCallback(){super.disconnectedCallback&&super.disconnectedCallback(),cn(this)}[p](e){super[p](e),e.opened&&cn(this)}[y](e,t){let n=super[y](e,t);return t.opened&&e.opened&&Object.assign(n,{dragSelect:!0}),n}}return t}async function sn(e){let t=this,n=t[E].elementsFromPoint(e.clientX,e.clientY);if(t.opened){let e=n.indexOf(t[i].source)>=0,r=t[i].popup,a=n.indexOf(r)>=0,o=r.frame&&n.indexOf(r.frame)>=0;e?t[O].dragSelect&&(t[T]=!0,t[D]({dragSelect:!1}),t[T]=!1):a||o||(t[T]=!0,await t.close(),t[T]=!1)}}function cn(e){e[O].opened&&e.isConnected?e[an]||(e[an]=sn.bind(e),document.addEventListener(`mouseup`,e[an])):e[an]&&(document.removeEventListener(`mouseup`,e[an]),e[an]=null)}function ln(e,t,n,r){let i=fn(e,n,r),a=0,o=0,s=n===`above`||n===`below`;switch(n){case`above`:a=i.y-t.top;break;case`below`:a=t.bottom-i.y;break;case`left`:o=i.x-t.left;break;case`right`:o=t.right-i.x}switch(r){case`bottom`:a=i.y-t.top;break;case`center`:s?o=t.width:a=t.height;break;case`stretch`:s?o=e.width:a=e.height;break;case`left`:o=t.right-i.x;break;case`right`:o=i.x-t.left;break;case`top`:a=t.bottom-i.y}return a=Math.max(0,a),o=Math.max(0,o),{height:a,width:o}}function un(e,t,n,r,i){let a=ln(n,i,e.direction,e.align),o=ln(n,i,t.direction,t.align),s=r.width<=a.width,c=r.height<=a.height,l=s||c,u=s&&c,d=r.width<=o.width,f=r.height<=o.height,p=d||f,m=d&&f,h=a.width*a.height,g=o.width*o.height;return u&&m?0:u?-1:m?1:l&&!p?-1:p&&!l?1:l&&h>g?-1:p&&g>h?1:h>g?-1:+(g>h)}function dn(e,t,n,r,i){let a=fn(e,r,i),{x:o,y:s,bottom:c,right:l}=n,u=0,d=0,f=t.height,p=t.width,m=r===`above`||r===`below`;switch(r){case`above`:d=a.y-t.height,c=a.y;break;case`below`:d=a.y,s=a.y;break;case`left`:u=a.x-t.width,l=a.x;break;case`right`:u=a.x,o=a.x}switch(i){case`bottom`:d=a.y-t.height,c=a.y;break;case`left`:u=a.x,o=a.x;break;case`center`:m?u=a.x-t.width/2:d=a.y-t.height/2;break;case`right`:u=a.x-t.width,l=a.x;break;case`stretch`:m?(u=a.x,p=e.width):(d=a.y,f=e.height);break;case`top`:d=a.y,s=a.y}return u=Math.max(u,o),d=Math.max(d,s),p=Math.min(p,l-u),f=Math.min(f,c-d),new DOMRect(u,d,p,f)}function fn(e,t,n){let r=0,i=0,a=t===`above`||t===`below`;switch(t){case`above`:i=e.top;break;case`below`:i=e.bottom;break;case`left`:case`right`:r=e[t]}switch(n){case`bottom`:case`top`:i=e[n];break;case`left`:case`right`:r=e[n];break;case`center`:a?r=e.left+e.width/2:i=e.top+e.height/2;break;case`stretch`:a?r=e.left:i=e.top}return{x:r,y:i}}function pn(e,t,n,r){let i=mn(r),a=hn(i.direction,i.align);a.sort((r,i)=>un(r,i,e,t,n));let o=a[0];return o.rect=dn(e,t,n,o.direction,o.align),o}function mn(e){let{align:t,direction:n,rightToLeft:r}=e,i={above:`above`,below:`below`,column:`below`,"column-reverse":`above`,left:`left`,right:`right`,row:r?`left`:`right`,"row-reverse":r?`right`:`left`}[n]||`below`,a={above:`horizontal`,below:`horizontal`,left:`vertical`,right:`vertical`}[i],o={horizontal:`left`,vertical:`top`}[a];return{align:{horizontal:{center:`center`,end:r?`left`:`right`,left:`left`,right:`right`,start:r?`right`:`left`,stretch:`stretch`},vertical:{bottom:`bottom`,center:`center`,end:`bottom`,start:`top`,stretch:`stretch`,top:`top`}}[a][t]||o,direction:i,rightToLeft:r}}function hn(e,t){let n={above:`below`,below:`above`,left:`right`,right:`left`},r={top:`bottom`,bottom:`top`,left:`right`,right:`left`},i=[{align:t,direction:e}];return t===`center`||t===`stretch`?i.push({align:t,direction:n[e]}):(i.push({align:r[t],direction:e}),i.push({align:t,direction:n[e]}),i.push({align:r[t],direction:n[e]})),i}var gn=Symbol(`implicitCloseListener`),_n=new URLSearchParams(location.search).get(`elixdebugpopup`)===`true`;function vn(e){class t extends e{get closeOnWindowResize(){return this[O].closeOnWindowResize}set closeOnWindowResize(e){this[D]({closeOnWindowResize:e})}get[s](){return Object.assign(super[s]||{},{closeOnWindowResize:!0,role:`alert`})}[u](e){let t=!1;return e.key===`Escape`&&(this.close({canceled:`Escape`}),t=!0),t||super.keydown&&super.keydown(e)||!1}[l](e){if(super[l]&&super[l](e),this[o]&&(_n||this.addEventListener(`blur`,xn.bind(this))),e.role){let{role:e}=this[O];this.setAttribute(`role`,e)}}[p](e){super[p]&&super[p](e),e.opened&&(this.opened?(`requestIdleCallback`in window?window.requestIdleCallback:setTimeout)(()=>{this.opened&&yn(this)}):bn(this))}get role(){return super.role}set role(e){super.role=e,this[F]||this[D]({role:e})}}return t}function yn(e){e[gn]=Sn.bind(e),_n||window.addEventListener(`blur`,e[gn]),window.addEventListener(`resize`,e[gn]),window.addEventListener(`scroll`,e[gn])}function bn(e){e[gn]&&(_n||window.removeEventListener(`blur`,e[gn]),window.removeEventListener(`resize`,e[gn]),window.removeEventListener(`scroll`,e[gn]),e[gn]=null)}async function xn(e){let t=this,n=e.relatedTarget||document.activeElement;n instanceof Element&&!V(t,n)&&(t[T]=!0,await t.close({canceled:`window blur`}),t[T]=!1)}async function Sn(e){let t=this,n=e.type!==`resize`||t[O].closeOnWindowResize;!H(t,e)&&n&&(t[T]=!0,await t.close({canceled:`window ${e.type}`}),t[T]=!1)}var Cn=le(vn(te)),wn=class extends Cn{[l](e){super[l](e),e.backdropPartType&&(this[i].backdrop.addEventListener(`mousedown`,Tn.bind(this)),`PointerEvent`in window||this[i].backdrop.addEventListener(`touchend`,Tn))}get[k](){let e=super[k];return e.content.append(L.html`
        <style>
          :host {
            display: grid;
            grid-template: minmax(0, max-content) / minmax(0, max-content);
          }
        </style>
      `),e}};async function Tn(e){let t=this;t[T]=!0,await t.close({canceled:`mousedown outside`}),t[T]=!1,e.preventDefault(),e.stopPropagation()}var En=Symbol(`resizeListener`),Dn=ie(ee(Qt(fe(z)))),On=class extends Dn{get[s](){return Object.assign(super[s],{ariaHasPopup:`true`,popupAlign:`start`,popupDirection:`column`,popupLayout:null,popupPartType:wn,sourcePartType:`div`})}get[w](){return this[i].source}get frame(){return this[i].popup.frame}get popupAlign(){return this[O].popupAlign}set popupAlign(e){this[D]({popupAlign:e})}get popupDirection(){return this[O].popupDirection}set popupDirection(e){this[D]({popupDirection:e})}get popupPartType(){return this[O].popupPartType}set popupPartType(e){this[D]({popupPartType:e})}[l](e){if(super[l](e),Mn(this[E],this[O],e),this[o]||e.ariaHasPopup){let{ariaHasPopup:e}=this[O];e===null?this[w].removeAttribute(`aria-haspopup`):this[w].setAttribute(`aria-haspopup`,this[O].ariaHasPopup)}if(e.popupPartType&&(this[i].popup.addEventListener(`open`,()=>{this.opened||(this[T]=!0,this.open(),this[T]=!1)}),this[i].popup.addEventListener(`close`,e=>{if(!this.closed){this[T]=!0;let t=e.detail.closeResult;this.close(t),this[T]=!1}})),e.opened||e.popupLayout){let{opened:e,popupLayout:t}=this[O],n={height:``,left:``,opacity:``,top:``,width:``};if(e){if(!t)n.opacity=0;else{let{align:e,direction:r,rect:i}=t,a=e===`stretch`,o=r===`above`||r===`below`;Object.assign(n,{gridTemplateColumns:o&&a?`minmax(0, 1fr)`:``,gridTemplateRows:!o&&a?`minmax(0, 1fr)`:``,height:`${i.height}px`,left:`${i.left}px`,top:`${i.top}px`,width:`${i.width}px`})}}Object.assign(this[i].popup.style,n)}if(e.opened){let{opened:e}=this[O];this[i].popup.opened=e}if(e.disabled&&`disabled`in this[i].source){let{disabled:e}=this[O];this[i].source.disabled=e}if(e.popupLayout){let{popupLayout:e}=this[O];if(e){let{align:t,direction:n}=e,r=this[i].popup;`position`in r&&(r.position=n),`align`in r&&(r.align=t)}}}[p](e){super[p](e);let{opened:t}=this[O];e.opened?t?Pn(this):jn(this):e.popupLayout&&this[O].opened&&!this[O].popupLayout&&An(this)}get sourcePartType(){return this[O].sourcePartType}set sourcePartType(e){this[D]({sourcePartType:e})}[y](e,t){let n=super[y](e,t);return(t.opened&&!e.opened||e.opened&&(t.popupAlign||t.popupDirection||t.rightToLeft))&&Object.assign(n,{popupLayout:null}),n}get[k](){let e=super[k];return e.content.append(L.html`
      <style>
        :host {
          display: inline-block;
          position: relative;
        }

        [part~="source"] {
          height: 100%;
          -webkit-tap-highlight-color: transparent;
          touch-action: manipulation;
          width: 100%;
        }

        [part~="popup"] {
          outline: none;
          position: fixed;
        }
      </style>
      <div id="source" part="source">
        <slot name="source"></slot>
      </div>
      <div id="popup" part="popup" exportparts="backdrop, frame" role="none">
        <slot></slot>
      </div>
    `),Mn(e.content,this[O]),e}};function kn(e){let t=e;t[En]=()=>{An(e)},(window.visualViewport||window).addEventListener(`resize`,t[En])}function An(e){let{popupAlign:t,popupDirection:n,rightToLeft:r}=e[O],a=e[i].source.getBoundingClientRect(),o=e[i].popup.getBoundingClientRect();e[i].popup.frame&&(o.height=e[i].popup[i].frame.scrollHeight,o.width=e[i].popup[i].frame.scrollWidth);let s=pn(a,o,Nn(),{align:t,direction:n,rightToLeft:r});e[D]({popupLayout:s})}function jn(e){let t=e;t[En]&&((window.visualViewport||window).removeEventListener(`resize`,t[En]),t[En]=null)}function Mn(e,t,n){if(!n||n.popupPartType){let{popupPartType:n}=t,r=e.getElementById(`popup`);r&&M(r,n)}if(!n||n.sourcePartType){let{sourcePartType:n}=t,r=e.getElementById(`source`);r&&M(r,n)}}function Nn(){let e=window.visualViewport;return e?new DOMRect(e.offsetLeft,e.offsetTop,e.width,e.height):new DOMRect(0,0,window.innerWidth,window.innerHeight)}function Pn(e){setTimeout(()=>{e[O].opened&&(An(e),kn(e))})}var Fn=new URLSearchParams(location.search).get(`elixdebugpopup`)===`true`,In=ae(le(on(On))),Ln=class extends In{get[s](){return Object.assign(super[s],{sourcePartType:`button`})}[u](e){let t;switch(e.key){case` `:case`ArrowDown`:case`ArrowUp`:this.closed&&(this.open(),t=!0);break;case`Enter`:this.opened||(this.open(),t=!0);break;case`Escape`:this.opened&&(this.close({canceled:`Escape`}),t=!0)}if(t=super[u]&&super[u](e),!t&&this.opened&&!e.metaKey&&!e.altKey)switch(e.key){case`ArrowDown`:case`ArrowLeft`:case`ArrowRight`:case`ArrowUp`:case`End`:case`Home`:case`PageDown`:case`PageUp`:case` `:t=!0}return t}[l](e){if(super[l](e),this[o]&&(Fn||this.addEventListener(`blur`,Rn.bind(this)),this[i].source.addEventListener(`focus`,async e=>{let t=H(this[i].popup,e),n=this[O].popupHeight!==null;!t&&this.opened&&n&&(this[T]=!0,await this.close(),this[T]=!1)})),e.opened){let{opened:e}=this[O];this.toggleAttribute(`opened`,e)}e.sourcePartType&&this[i].source.addEventListener(`mousedown`,e=>{if(this.disabled){e.preventDefault();return}let t=e;t.button&&t.button!==0||(setTimeout(()=>{this.opened||(this[T]=!0,this.open(),this[T]=!1)}),e.stopPropagation())}),e.popupPartType&&this[i].popup.removeAttribute(`tabindex`)}get[k](){let e=super[k];return e.content.append(L.html`
        <style>
          [part~="source"] {
            cursor: default;
            outline: none;
            -webkit-tap-highlight-color: transparent;
            touch-action: manipulation;
            -moz-user-select: none;
            -ms-user-select: none;
            -webkit-user-select: none;
            user-select: none;
          }

          :host([opened][focus-visible]) {
            outline: none;
          }
        </style>
      `),e}};async function Rn(e){let t=this,n=e.relatedTarget||document.activeElement;n instanceof Element&&!V(t,n)&&(t[T]=!0,await t.close({canceled:`blur`}),t[T]=!1)}var zn=Symbol(`documentMousemoveListener`);function Bn(e){class t extends e{connectedCallback(){super.connectedCallback(),Hn(this)}get[s](){return Object.assign(super[s]||{},{currentIndex:-1,hasHoveredOverItemSinceOpened:!1,popupList:null})}disconnectedCallback(){super.disconnectedCallback&&super.disconnectedCallback(),Hn(this)}[u](e){let t=!1;return e.key===`Enter`&&this.opened&&(Un(this),t=!0),t||super[u]&&super[u](e)||!1}[l](e){if(super[l]&&super[l](e),e.popupList){let{popupList:e}=this[O];e&&(e.addEventListener(`mouseup`,async e=>{let t=this[O].currentIndex;this[O].dragSelect||t>=0?(e.stopPropagation(),this[T]=!0,await Un(this),this[T]=!1):e.stopPropagation()}),e.addEventListener(`currentindexchange`,e=>{this[T]=!0;let t=e;this[D]({currentIndex:t.detail.currentIndex}),this[T]=!1}))}if(e.currentIndex||e.popupList){let{currentIndex:e,popupList:t}=this[O];t&&`currentIndex`in t&&(t.currentIndex=e)}}[p](e){if(super[p]&&super[p](e),e.opened){if(this[O].opened){let{popupList:e}=this[O];e.scrollCurrentItemIntoView&&setTimeout(()=>{e.scrollCurrentItemIntoView()})}Hn(this)}}[y](e,t){let n=super[y]?super[y](e,t):{};return t.opened&&e.opened&&Object.assign(n,{hasHoveredOverItemSinceOpened:!1}),n}}return t}function Vn(e){let t=this,{hasHoveredOverItemSinceOpened:n,opened:r}=t[O];if(r){let r=e.composedPath?e.composedPath()[0]:e.target,i=t.items;if(r&&r instanceof Node&&i){let e=ne(i,r),a=i[e],o=a&&!a.disabled?e:-1;(n||o>=0)&&o!==t[O].currentIndex&&(t[T]=!0,t[D]({currentIndex:o}),o>=0&&!n&&t[D]({hasHoveredOverItemSinceOpened:!0}),t[T]=!1)}}}function Hn(e){e[O].opened&&e.isConnected?e[zn]||(e[zn]=Vn.bind(e),document.addEventListener(`mousemove`,e[zn])):e[zn]&&(document.removeEventListener(`mousemove`,e[zn]),e[zn]=null)}async function Un(e){let t=e[T],n=e[O].currentIndex>=0,r=e.items;if(r){let i=n?r[e[O].currentIndex]:void 0,a=e[O].popupList;n&&`flashCurrentItem`in a&&await a.flashCurrentItem();let o=e[T];e[T]=t,await e.close(i),e[T]=o}}var Wn=Bn(Ln),Gn=class extends Wn{get[s](){return Object.assign(super[s],{menuPartType:rn})}get items(){let e=this[i]&&this[i].menu;return e?e.items:null}get menuPartType(){return this[O].menuPartType}set menuPartType(e){this[D]({menuPartType:e})}[l](e){if(super[l](e),Kn(this[E],this[O],e),e.menuPartType&&(this[i].menu.addEventListener(`blur`,async e=>{let t=e.relatedTarget||document.activeElement;this.opened&&!V(this[i].menu,t)&&(this[T]=!0,await this.close(),this[T]=!1)}),this[i].menu.addEventListener(`mousedown`,e=>{e.button===0&&this.opened&&(e.stopPropagation(),e.preventDefault())})),e.opened){let{opened:e}=this[O];this[i].source.setAttribute(`aria-expanded`,e.toString())}}[p](e){super[p](e),e.menuPartType&&this[D]({popupList:this[i].menu})}[y](e,t){let n=super[y](e,t);return t.opened&&!e.opened&&Object.assign(n,{currentIndex:-1}),n}get[k](){let e=super[k],t=e.content.querySelector(`slot:not([name])`);return t&&t.replaceWith(L.html`
        <div id="menu" part="menu">
          <slot></slot>
        </div>
      `),Kn(e.content,this[O]),e.content.append(L.html`
      <style>
        [part~="menu"] {
          max-height: 100%;
        }
      </style>
    `),e}};function Kn(e,t,n){if(!n||n.menuPartType){let{menuPartType:n}=t,r=e.getElementById(`menu`);r&&M(r,n)}}var qn=ie(z),Jn=class extends qn{get[s](){return Object.assign(super[s],{direction:`down`})}get direction(){return this[O].direction}set direction(e){this[D]({direction:e})}[l](e){if(super[l](e),e.direction){let{direction:e}=this[O];this[i].downIcon.style.display=e===`down`?`block`:`none`,this[i].upIcon.style.display=e===`up`?`block`:`none`}}get[k](){return ce.html`
      <style>
        :host {
          display: inline-block;
        }
      </style>
      <div id="downIcon" part="toggle-icon down-icon">
        <slot name="down-icon"></slot>
      </div>
      <div id="upIcon" part="toggle-icon up-icon">
        <slot name="up-icon"></slot>
      </div>
    `}};function Yn(e){class t extends e{get[s](){return Object.assign(super[s]||{},{popupTogglePartType:Jn})}get popupTogglePartType(){return this[O].popupTogglePartType}set popupTogglePartType(e){this[D]({popupTogglePartType:e})}[l](e){if(super[l](e),Xn(this[E],this[O],e),e.popupDirection||e.popupTogglePartType){let{popupDirection:e}=this[O],t=e===`above`||e===`column-reverse`?`up`:`down`,n=this[i].popupToggle;`direction`in n&&(n.direction=t)}if(e.disabled){let{disabled:e}=this[O];this[i].popupToggle.disabled=e}}get[k](){let e=super[k],t=e.content.querySelector(`[part~="source"]`);return t&&t.append(L.html`
          <div
            id="popupToggle"
            part="popup-toggle"
            exportparts="toggle-icon, down-icon, up-icon"
            tabindex="-1"
          ></div>
      `),Xn(e.content,this[O]),e.content.append(L.html`
      <style>
        [part~="popup-toggle"] {
          outline: none;
        }

        [part~="source"] {
          align-items: center;
          display: flex;
        }
      </style>
    `),e}}return t}function Xn(e,t,n){if(!n||n.popupTogglePartType){let{popupTogglePartType:n}=t,r=e.getElementById(`popupToggle`);r&&M(r,n)}}var Zn=class extends rn{get[k](){let e=super[k];return e.content.append(L.html`
        <style>
          :host ::slotted(*) {
            padding: 0.25em 1em;
          }
          
          :host ::slotted([current]) {
            background: highlight;
            color: highlighttext;
          }

          @media (pointer: coarse) {
            ::slotted(*) {
              padding: 1em;
            }
          }
        </style>
      `),e}},Qn=class extends Jn{get[k](){let e=super[k],t=e.content.getElementById(`downIcon`),n=L.html`
      <svg
        id="downIcon"
        part="toggle-icon down-icon"
        xmlns="http://www.w3.org/2000/svg"
        viewBox="0 0 10 5"
      >
        <path d="M 0 0 l5 5 5 -5 z" />
      </svg>
    `.firstElementChild;t&&n&&P(t,n);let r=e.content.getElementById(`upIcon`),i=L.html`
      <svg
        id="upIcon"
        part="toggle-icon up-icon"
        xmlns="http://www.w3.org/2000/svg"
        viewBox="0 0 10 5"
      >
        <path d="M 0 5 l5 -5 5 5 z" />
      </svg>
    `.firstElementChild;return r&&i&&P(r,i),e.content.append(L.html`
        <style>
          :host {
            align-items: center;
            display: inline-flex;
            padding: 2px;
          }

          :host(:not([disabled])):hover {
            background: #eee;
          }

          [part~="toggle-icon"] {
            fill: currentColor;
            height: 10px;
            margin: 0.25em;
            width: 10px;
          }
        </style>
      `),e}},$n=class extends N{},er=class extends wn{get[s](){return Object.assign(super[s],{backdropPartType:$n,framePartType:ue})}},tr=class extends Yn(Gn){get[s](){return Object.assign(super[s],{menuPartType:Zn,popupPartType:er,popupTogglePartType:Qn,sourcePartType:I})}get[k](){let e=super[k];return e.content.append(L.html`
        <style>
          [part~="menu"] {
            background: window;
            border: none;
            padding: 0.5em 0;
          }
        </style>
      `),e}},nr=class extends se{get[k](){let e=super[k];return e.content.append(L.html`
        <style>
          [part~="button"] {
            background: var(--main-bg-color);
            border: 1px solid #ccc;
          }
        </style>
      `),e}},rr=class extends tr{get[s](){return Object.assign(super[s],{sourcePartType:nr})}};customElements.define(`elix-menu-button`,rr);var ir=document.createElement(`template`);ir.innerHTML=`
  <style>
  :host {
    padding: 0px;
  }
  elix-menu-button::part(menu) {
    background-color: var(--icon-bg-color) !important;
    color: #fff;
  }
  elix-menu-button::part(popup-toggle) {
    padding: 0.25em 0.30em !important
  }
  :host ::slotted([current]){
    background-color: var(--icon-bg-color-hover) !important;
    color: #fff;
  }
  :host ::slotted(*){
    padding: 0.25em 1.25em 0.25em 0.25em !important;
    margin: 2px;
  }
  </style>

  <elix-menu-button id="MenuButton" aria-label="Main Menu">
    <slot></slot>
  </elix-menu-button>

`;var ar=class extends HTMLElement{constructor(){super(),this._shadowRoot=this.attachShadow({mode:`open`}),this._shadowRoot.append(ir.content.cloneNode(!0)),this.$menu=this._shadowRoot.querySelector(`elix-menu-button`),this.$label=this.$menu.shadowRoot.querySelector(`#popupToggle`).shadowRoot,this.imgPath=svgEditor.configObj.curConfig.imgPath}static get observedAttributes(){return[`label`,`src`]}attributeChangedCallback(e,t,n){let r=new Image;if(t!==n)switch(e){case`src`:r.src=this.imgPath+`/`+n,r.width=24,r.height=24,r.alt=`logo`,this.$label.prepend(r);break;case`label`:this.$label.prepend(n);break;default:console.error(`unknown attribute: ${e}`)}}get label(){return this.getAttribute(`label`)}set label(e){this.setAttribute(`label`,e)}get src(){return this.getAttribute(`src`)}set src(e){this.setAttribute(`src`,e)}};customElements.define(`se-menu`,ar);var or=class extends Zn{};customElements.define(`elix-menu`,or);var sr=document.createElement(`template`);sr.innerHTML=`
  <style>
  </style>
  <elix-menu-item>
    <div style="display:flex; align-items: center;">
      <img src="logo.svg" alt="icon" style="display:none;" width="24"/>
      <span style="margin-left: 7px;"></span>
    </div>
  </elix-menu-item>
`;var cr=class extends HTMLElement{constructor(){super(),this._shadowRoot=this.attachShadow({mode:`open`}),this._shadowRoot.append(sr.content.cloneNode(!0)),this.$img=this._shadowRoot.querySelector(`img`),this.$label=this._shadowRoot.querySelector(`span`),this.$menuitem=this._shadowRoot.querySelector(`elix-menu-item`),this.$svg=this.$menuitem.shadowRoot.querySelector(`#checkmark`),this.$svg.setAttribute(`style`,`display: none;`),this.imgPath=svgEditor.configObj.curConfig.imgPath}static get observedAttributes(){return[`label`,`src`]}attributeChangedCallback(e,t,n){let r=``;if(t!==n)switch(e){case`src`:this.$img.style.display=`inline-block`,this.$img.setAttribute(`src`,this.imgPath+`/`+n);break;case`label`:r=this.getAttribute(`shortcut`),this.$label.textContent=`${X(n)} ${r?`(${r})`:``}`;break;default:console.error(`unknown attribute: ${e}`)}}get label(){return this.getAttribute(`label`)}set label(e){this.setAttribute(`label`,e)}get src(){return this.getAttribute(`src`)}set src(e){this.setAttribute(`src`,e)}connectedCallback(){let e=this.getAttribute(`shortcut`);e&&document.addEventListener(`keydown`,t=>{if(t.target.nodeName!==`BODY`)return;let n=`${t.metaKey?`meta+`:``}${t.ctrlKey?`ctrl+`:``}${t.shiftKey?`shift+`:``}${t.key.toUpperCase()}`;e===n&&getComputedStyle(this).display!==`none`&&(this.id&&document.getElementById(this.id).click(),t.preventDefault())})}};customElements.define(`se-menu-item`,cr);var lr=document.createElement(`template`);lr.innerHTML=`
<style>
#select-container {
  margin-top: 10px;
  display: inline-block;
}

#select-container:hover {
  background-color: var(--icon-bg-color-hover);
}

#select-container::part(value) {
  background-color: var(--main-bg-color);
}

#select-container::part(popup-toggle) {
  display: none;
}
::slotted(*) {
  padding:0;
  width:100%;
}

.closed {
  display: none;
}

#options-container {
  position: fixed;
}

</style>
  <label>Label</label>
  <div id="select-container" tabindex="0">
    <div id="selected-value"></div>
    <div id="options-container">
      <slot></slot>
    </div>
  </div>

`;var ur=class extends HTMLElement{constructor(){super(),this._shadowRoot=this.attachShadow({mode:`open`}),this._shadowRoot.append(lr.content.cloneNode(!0)),this.$dropdown=this._shadowRoot.querySelector(`#select-container`),this.$label=this._shadowRoot.querySelector(`label`),this.$selection=this.$dropdown.querySelector(`#selected-value`),this.items=this.querySelectorAll(`se-list-item`),this.imgPath=svgEditor.configObj.curConfig.imgPath,this.$optionsContainer=this._shadowRoot.querySelector(`#options-container`),this.$optionsContainer.classList.add(`closed`),this.$selection.addEventListener(`click`,this.toggleList),this.updateSelectedValue(this.items[0].getAttribute(`value`)),this.isDropdownOpen=!1}toggleList=e=>{this.isDropdownOpen?this.closeDropdown():(this.openDropdown(),this.setDropdownListPosition())};updateSelectedValue=e=>{Array.from(this.items).forEach(t=>{if(t.getAttribute(`value`)===e){if(t.setAttribute(`selected`,!0),t.hasAttribute(`src`)){for(;this.$selection.firstChild;)this.$selection.removeChild(this.$selection.firstChild);let e=document.createElement(`img`);e.src=this.imgPath+`/`+t.getAttribute(`src`),e.style.height=t.getAttribute(`img-height`),e.setAttribute(`title`,X(t.getAttribute(`title`))),this.$selection.append(e)}else this.$selection.textContent=X(t.getAttribute(`option`))}else t.setAttribute(`selected`,!1)})};static get observedAttributes(){return[`label`,`width`,`height`,`title`,`value`]}attributeChangedCallback(e,t,n){if(t!==n)switch(e){case`title`:this.$dropdown.setAttribute(`title`,X(n));break;case`label`:this.$label.textContent=X(n);break;case`height`:this.$dropdown.style.height=n;break;case`width`:this.$dropdown.style.width=n;break;case`value`:this.updateSelectedValue(n);break;default:console.error(`unknown attribute: ${e}`)}}get title(){return this.getAttribute(`title`)}set title(e){this.setAttribute(`title`,e)}get label(){return this.getAttribute(`label`)}set label(e){this.setAttribute(`label`,e)}get width(){return this.getAttribute(`width`)}set width(e){this.setAttribute(`width`,e)}get height(){return this.getAttribute(`height`)}set height(e){this.setAttribute(`height`,e)}openDropdown=()=>{this.isDropdownOpen=!0,this.$optionsContainer.classList.remove(`closed`)};closeDropdown=()=>{this.isDropdownOpen=!1,this.$optionsContainer.classList.add(`closed`)};setDropdownListPosition=()=>{let e=window.innerHeight,t=this.$selection.getBoundingClientRect(),n=this.$optionsContainer.getBoundingClientRect();t.bottom+n.height>e?(this.$optionsContainer.style.top=t.top-n.height+`px`,this.$optionsContainer.style.left=t.left+`px`):(this.$optionsContainer.style.top=t.bottom+`px`,this.$optionsContainer.style.left=t.left+`px`)};connectedCallback(){let e=this;this.$dropdown.addEventListener(`selectedindexchange`,t=>{if(t?.detail?.selectedItem!==void 0){let n=t.detail.selectedItem,r=new CustomEvent(`change`,{detail:{value:n}});e.dispatchEvent(r),e.value=n,e.setAttribute(`value`,n)}}),this.$dropdown.addEventListener(`focusout`,e=>{this.closeDropdown()}),window.addEventListener(`mousedown`,e=>{this.isDropdownOpen&&(e.target.closest(`se-list`)||(e.stopPropagation(),this.closeDropdown()))},{capture:!0})}};customElements.define(`se-list`,ur);var dr=document.createElement(`template`);dr.innerHTML=`
  <style>
  [aria-label="option"]{
    padding:0.25rem 0.125rem !important;
    background-color: var(--icon-bg-color);
  }
  [aria-label="option"]:hover{
    background-color: var(--icon-bg-color-hover);
  }

  .selected {
    background-color: var(--icon-bg-color-hover);
  }

  </style>
  <div aria-label="option">
    <img alt="icon" />
    <slot></slot>
  </div>
`;var fr=class extends HTMLElement{constructor(){super(),this._shadowRoot=this.attachShadow({mode:`open`}),this._shadowRoot.append(dr.content.cloneNode(!0)),this.$menuitem=this._shadowRoot.querySelector(`[aria-label=option]`),this.$img=this._shadowRoot.querySelector(`img`),this.$img.setAttribute(`style`,`display: none;`),this.imgPath=svgEditor.configObj.curConfig.imgPath,this.$menuitem.addEventListener(`mousedown`,e=>{this.$menuitem.dispatchEvent(new CustomEvent(`selectedindexchange`,{bubbles:!0,composed:!0,detail:{selectedItem:this.getAttribute(`value`)}}))})}static get observedAttributes(){return[`option`,`src`,`title`,`img-height`,`selected`]}attributeChangedCallback(e,t,n){if(t!==n)switch(e){case`option`:this.$menuitem.setAttribute(`option`,n),this.$menuitem.textContent=X(n);break;case`src`:this.$img.setAttribute(`style`,`display: block;`),this.$img.setAttribute(`src`,this.imgPath+`/`+n);break;case`title`:this.$img.setAttribute(`title`,X(n));break;case`img-height`:this.$img.setAttribute(`height`,n);break;case`selected`:n===`true`?this.$menuitem.classList.add(`selected`):this.$menuitem.classList.remove(`selected`);break;default:console.error(`unknown attribute: ${e}`)}}get option(){return this.getAttribute(`option`)}set option(e){this.setAttribute(`option`,e)}get title(){return this.getAttribute(`title`)}set title(e){this.setAttribute(`title`,e)}get imgHeight(){return this.getAttribute(`img-height`)}set imgHeight(e){this.setAttribute(`img-height`,e)}get src(){return this.getAttribute(`src`)}set src(e){this.setAttribute(`src`,e)}};customElements.define(`se-list-item`,fr);function pr(e,t){return t===void 0&&(t=0),Math.round(e*10**t)/10**t}var mr=class{constructor(e,t,n,r){let i=this,a=e.querySelectorAll(`td.Text input`);function o(e){if(e.target.value!==``||e.target===b||(!n||e.target===n)&&n){if(!l(e))return e;switch(e.target){case p:switch(e.keyCode){case 38:return p.value=u.call(i,(p.value|0)+1,0,255),t.val(`r`,p.value,e.target),!1;case 40:return p.value=u.call(i,(p.value|0)-1,0,255),t.val(`r`,p.value,e.target),!1}break;case m:switch(e.keyCode){case 38:return m.value=u.call(i,(m.value|0)+1,0,255),t.val(`g`,m.value,e.target),!1;case 40:return m.value=u.call(i,(m.value|0)-1,0,255),t.val(`g`,m.value,e.target),!1}break;case h:switch(e.keyCode){case 38:return h.value=u.call(i,(h.value|0)+1,0,255),t.val(`b`,h.value,e.target),!1;case 40:return h.value=u.call(i,(h.value|0)-1,0,255),t.val(`b`,h.value,e.target),!1}break;case g:switch(e.keyCode){case 38:return g.value=u.call(i,Number.parseFloat(g.value)+1,0,100),t.val(`a`,pr(g.value*255/100,r),e.target),!1;case 40:return g.value=u.call(i,Number.parseFloat(g.value)-1,0,100),t.val(`a`,pr(g.value*255/100,r),e.target),!1}break;case _:switch(e.keyCode){case 38:return _.value=u.call(i,(_.value|0)+1,0,360),t.val(`h`,_.value,e.target),!1;case 40:return _.value=u.call(i,(_.value|0)-1,0,360),t.val(`h`,_.value,e.target),!1}break;case v:switch(e.keyCode){case 38:return v.value=u.call(i,(v.value|0)+1,0,100),t.val(`s`,v.value,e.target),!1;case 40:return v.value=u.call(i,(v.value|0)-1,0,100),t.val(`s`,v.value,e.target),!1}break;case y:switch(e.keyCode){case 38:return y.value=u.call(i,(y.value|0)+1,0,100),t.val(`v`,y.value,e.target),!1;case 40:return y.value=u.call(i,(y.value|0)-1,0,100),t.val(`v`,y.value,e.target),!1}}}}function s(e){if(e.target.value!==``||e.target===b||(!n||e.target===n)&&n){if(!l(e))return e;switch(e.target){case p:p.value=u.call(i,p.value,0,255),t.val(`r`,p.value,e.target);break;case m:m.value=u.call(i,m.value,0,255),t.val(`g`,m.value,e.target);break;case h:h.value=u.call(i,h.value,0,255),t.val(`b`,h.value,e.target);break;case g:g.value=u.call(i,g.value,0,100),t.val(`a`,pr(g.value*255/100,r),e.target);break;case _:_.value=u.call(i,_.value,0,360),t.val(`h`,_.value,e.target);break;case v:v.value=u.call(i,v.value,0,100),t.val(`s`,v.value,e.target);break;case y:y.value=u.call(i,y.value,0,100),t.val(`v`,y.value,e.target);break;case b:b.value=b.value.replace(/[^a-fA-F\d]/g,``).toLowerCase().substring(0,6),n&&n.val(b.value),t.val(`hex`,b.value===``?null:b.value,e.target);break;case n:n.value=n.value.replace(/[^a-fA-F\d]/g,``).toLowerCase().substring(0,6),b.val(n.value),t.val(`hex`,n.value===``?null:n.value,e.target);break;case x:x.value=x.value.replace(/[^a-fA-F\d]/g,``).toLowerCase().substring(0,2),t.val(`a`,x.value?Number.parseInt(x.value,16):null,e.target)}}}function c(e){if(t.value)switch(e.target){case p:t.value=`r`,p.value=t.value;break;case m:t.value=`g`,m.value=t.value;break;case h:t.value=`b`,h.value=t.value;break;case g:t.value=`a`,g.value=pr(t.value*100/255,r);break;case _:t.value=`h`,_.value=t.value;break;case v:t.value=`s`,v.value=t.value;break;case y:t.value=`v`,y.value=t.value;break;case b:case n:t.value=`hex`,b.value=t.value,n.value=t.value;break;case x:t.value=`ahex`,x.value=t.value.substring(6)}}function l(e){switch(e.keyCode){case 9:case 16:case 29:case 37:case 39:return!1;case 99:case 118:if(e.ctrlKey)return!1}return!0}function u(e,t,n){return e===``||isNaN(e)?t:e>n?n:e<t?t:e}function d(e,t){let i=e.val(`all`);t!==p&&(p.value=i?i.r:``),t!==m&&(m.value=i?i.g:``),t!==h&&(h.value=i?i.b:``),g&&t!==g&&(g.value=i?pr(i.a*100/255,r):``),t!==_&&(_.value=i?i.h:``),t!==v&&(v.value=i?i.s:``),t!==y&&(y.value=i?i.v:``),t!==b&&(n&&t!==n||!n)&&(b.value=i?i.hex:``),n&&t!==n&&t!==b&&(n.value=i?i.hex:``),x&&t!==x&&(x.value=i?i.ahex.substring(6):``)}function f(){p.removeEventListener(`keyup`,s),m.removeEventListener(`keyup`,s),h.removeEventListener(`keyup`,s),_.removeEventListener(`keyup`,s),v.removeEventListener(`keyup`,s),y.removeEventListener(`keyup`,s),b.removeEventListener(`keyup`,s),p.removeEventListener(`blur`,c),m.removeEventListener(`blur`,c),h.removeEventListener(`blur`,c),_.removeEventListener(`blur`,c),v.removeEventListener(`blur`,c),y.removeEventListener(`blur`,c),b.removeEventListener(`blur`,c),p.removeEventListener(`keydown`,o),m.removeEventListener(`keydown`,o),h.removeEventListener(`keydown`,o),_.removeEventListener(`keydown`,o),v.removeEventListener(`keydown`,o),y.removeEventListener(`keydown`,o),g!==null&&(g.removeEventListener(`keyup`,s),g.removeEventListener(`blur`,c),g.removeEventListener(`keydown`,o)),x!==null&&(x.removeEventListener(`keyup`,s),x.removeEventListener(`blur`,c)),n!==null&&(n.removeEventListener(`keyup`,s),n.removeEventListener(`blur`,c)),t.unbind(d),p=null,m=null,h=null,g=null,_=null,v=null,y=null,b=null,x=null}let p=a[3],m=a[4],h=a[5],g=a.length>7?a[6]:null,_=a[0],v=a[1],y=a[2],b=a[a.length>7?7:6],x=a.length>7?a[8]:null;Object.assign(i,{destroy:f}),p.addEventListener(`keyup`,s),m.addEventListener(`keyup`,s),h.addEventListener(`keyup`,s),_.addEventListener(`keyup`,s),v.addEventListener(`keyup`,s),y.addEventListener(`keyup`,s),b.addEventListener(`keyup`,s),p.addEventListener(`blur`,c),m.addEventListener(`blur`,c),h.addEventListener(`blur`,c),_.addEventListener(`blur`,c),v.addEventListener(`blur`,c),y.addEventListener(`blur`,c),b.addEventListener(`blur`,c),p.addEventListener(`keydown`,o),m.addEventListener(`keydown`,o),h.addEventListener(`keydown`,o),_.addEventListener(`keydown`,o),v.addEventListener(`keydown`,o),y.addEventListener(`keydown`,o),g!==null&&(g.addEventListener(`keyup`,s),g.addEventListener(`blur`,c),g.addEventListener(`keydown`,o)),x!==null&&(x.addEventListener(`keyup`,s),x.addEventListener(`blur`,c)),n!==null&&(n.addEventListener(`keyup`,s),n.addEventListener(`blur`,c)),t.bind(d)}},hr=e=>{let t=0,n=0;if(e?.offsetParent){let r=e;do t+=r.offsetLeft,n+=r.offsetTop,r=r.offsetParent;while(r)}return{left:t,top:n}},gr=e=>e&&typeof e==`object`&&!Array.isArray(e),_r=(e,t)=>{let n={...e};if(gr(e)&&gr(t))for(let r of Object.keys(t))n[r]=gr(t[r])&&r in e?_r(e[r],t[r]):t[r];return n},vr=(e,t,n)=>{let r=[],i={".":(e,t)=>e.classList?.contains(t.slice(1)),"#":(e,t)=>e.id===t.slice(1),"[":(e,t)=>e.hasAttribute(t.slice(1,-1)),tag:(e,t)=>e.tagName?.toLowerCase()===t},a=e=>{if(!e)return null;let t=e.charAt(0);return i[t]||i.tag},o=a(t),s=a(n);for(let i=e;i&&i!==document&&!(t&&o?.(i,t));i=i.parentNode)(!n||s?.(i,n))&&r.push(i);return r.length>0?r:null},yr=e=>e==null,br=class{constructor(e,t){let n=this;function r(e){T.forEach(t=>{t.call(n,n,e)})}function i(t){let r=hr(e);m={l:r.left|0,t:r.top|0},clearTimeout(h),h=setTimeout(function(){s.call(n,t)},0),document.addEventListener(`mousemove`,a),document.addEventListener(`mouseup`,o),t.preventDefault()}function a(e){return clearTimeout(h),h=setTimeout(function(){s.call(n,e)},0),e.stopPropagation(),e.preventDefault(),!1}function o(e){return document.removeEventListener(`mousemove`,a),document.removeEventListener(`mouseup`,o),e.stopPropagation(),e.preventDefault(),!1}function s(t){let r=e.w,i=e.h,a=t.pageX-m.l,o=t.pageY-m.t;a<0?a=0:a>r&&(a=r),o<0?o=0:o>i&&(o=i),l.call(n,`xy`,{x:a/r*b+v,y:o/i*C+x})}function c(){let t=e.w,n=e.h,r=w.w,i=w.h,a=0,o=0;setTimeout(function(){b>0&&(a=g===y?t:g/b*t|0),C>0&&(o=_===S?n:_/C*n|0),r>=t?a=(t>>1)-(r>>1):a-=r>>1,i>=n?o=(n>>1)-(i>>1):o-=i>>1,w.style.left=a+`px`,w.style.top=o+`px`})}function l(e,t,i){if(t===void 0)switch(yr(e)&&(e=`xy`),e.toLowerCase()){case`x`:return g;case`y`:return _;default:return{x:g,y:_}}if(!yr(i)&&i===n)return;let a=!1,o,s;switch(yr(e)&&(e=`xy`),e.toLowerCase()){case`x`:o=t&&(t.x&&t.x|0||t|0)||0;break;case`y`:s=t&&(t.y&&t.y|0||t|0)||0;break;default:o=t&&t.x&&t.x|0||0,s=t&&t.y&&t.y|0||0}yr(o)||(o<v?o=v:o>y&&(o=y),g!==o&&(g=o,a=!0)),yr(s)||(s<x?s=x:s>S&&(s=S),_!==s&&(_=s,a=!0)),a&&r.call(n,i||n)}function u(e,t){if(t===void 0)switch(yr(e)&&(e=`all`),e.toLowerCase()){case`minx`:return v;case`maxx`:return y;case`rangex`:return{minX:v,maxX:y,rangeX:b};case`miny`:return x;case`maxy`:return S;case`rangey`:return{minY:x,maxY:S,rangeY:C};default:return{minX:v,maxX:y,rangeX:b,minY:x,maxY:S,rangeY:C}}let n,r,i,a;switch(yr(e)&&(e=`all`),e.toLowerCase()){case`minx`:n=t&&(t.minX&&t.minX|0||t|0)||0;break;case`maxx`:r=t&&(t.maxX&&t.maxX|0||t|0)||0;break;case`rangex`:n=t&&t.minX&&t.minX|0||0,r=t&&t.maxX&&t.maxX|0||0;break;case`miny`:i=t&&(t.minY&&t.minY|0||t|0)||0;break;case`maxy`:a=t&&(t.maxY&&t.maxY|0||t|0)||0;break;case`rangey`:i=t&&t.minY&&t.minY|0||0,a=t&&t.maxY&&t.maxY|0||0;break;default:n=t&&t.minX&&t.minX|0||0,r=t&&t.maxX&&t.maxX|0||0,i=t&&t.minY&&t.minY|0||0,a=t&&t.maxY&&t.maxY|0||0}!yr(n)&&v!==n&&(v=n,b=y-v),!yr(r)&&y!==r&&(y=r,b=y-v),!yr(i)&&x!==i&&(x=i,C=S-x),!yr(a)&&S!==a&&(S=a,C=S-x)}function d(e){typeof e==`function`&&T.push(e)}function f(e){if(typeof e!=`function`)return;let t;for(;t=T.includes(e);)T.splice(t,1)}function p(){document.removeEventListener(`mousemove`,a),document.removeEventListener(`mouseup`,o),e.removeEventListener(`mousedown`,i),e=null,w=null,T=null}let m,h,g=0,_=0,v=0,y=100,b=100,x=0,S=100,C=100,w=e.querySelector(`img`),T=[];Object.assign(n,{val:l,range:u,bind:d,unbind:f,destroy:p}),w.src=t.arrow&&t.arrow.image,w.w=t.arrow&&t.arrow.width||parseFloat(getComputedStyle(w,null).width.replace(`px`,``)),w.h=t.arrow&&t.arrow.height||parseFloat(getComputedStyle(w,null).height.replace(`px`,``)),e.w=t.map&&t.map.width||parseFloat(getComputedStyle(e,null).width.replace(`px`,``)),e.h=t.map&&t.map.height||parseFloat(getComputedStyle(e,null).height.replace(`px`,``)),e.addEventListener(`mousedown`,i),d.call(n,c)}};function Z(e,t){return t===void 0&&(t=0),Math.round(e*10**t)/10**t}var Q=e=>e==null,{Color:$,List:xr,ColorMethods:Sr}={List:[],Color:function(e){let t=this;function n(e){for(let n=0;n<m.length;n++)m[n].call(t,t,e)}function r(e,i,a){let o=!!i;if(o&&i.ahex===``&&(i.ahex=`00000000`),!o){let n;if((Q(e)||e===``)&&(e=`all`),Q(s))return null;switch(e.toLowerCase()){case`ahex`:return Sr.rgbaToHex({r:s,g:c,b:l,a:u});case`hex`:return r(`ahex`).substring(0,6);case`all`:return{r:s,g:c,b:l,a:u,h:d,s:f,v:p,hex:r.call(t,`hex`),ahex:r.call(t,`ahex`)};default:{n={};let t=e.length;[...e].forEach(e=>{switch(e){case`r`:t===1?n=s:n.r=s;break;case`g`:t===1?n=c:n.g=c;break;case`b`:t===1?n=l:n.b=l;break;case`a`:t===1?n=u:n.a=u;break;case`h`:t===1?n=d:n.h=d;break;case`s`:t===1?n=f:n.s=f;break;case`v`:t===1?n=p:n.v=p}})}}return typeof n==`object`&&!Object.keys(n).length?r.call(t,`all`):n}if(!Q(a)&&a===t)return;Q(e)&&(e=``);let m=!1;if(Q(i))Q(s)||(s=null,m=!0),Q(c)||(c=null,m=!0),Q(l)||(l=null,m=!0),Q(u)||(u=null,m=!0),Q(d)||(d=null,m=!0),Q(f)||(f=null,m=!0),Q(p)||(p=null,m=!0),m&&n.call(t,a||t);else switch(e.toLowerCase()){case`ahex`:case`hex`:{let n=Sr.hexToRgba(i&&(i.ahex||i.hex)||i||`none`);r.call(t,`rgba`,{r:n.r,g:n.g,b:n.b,a:e===`ahex`?n.a:Q(u)?255:u},a);break}default:{if(i&&(!Q(i.ahex)||!Q(i.hex))){r.call(t,`ahex`,i.ahex||i.hex||`00000000`,a);return}let o={},h=!1,g=!1;if(i.r!==void 0&&!e.includes(`r`)&&(e+=`r`),i.g!==void 0&&!e.includes(`g`)&&(e+=`g`),i.b!==void 0&&!e.includes(`b`)&&(e+=`b`),i.a!==void 0&&!e.includes(`a`)&&(e+=`a`),i.h!==void 0&&!e.includes(`h`)&&(e+=`h`),i.s!==void 0&&!e.includes(`s`)&&(e+=`s`),i.v!==void 0&&!e.includes(`v`)&&(e+=`v`),[...e].forEach(e=>{switch(e){case`r`:if(g)return;h=!0,o.r=i.r&&i.r|0||i|0||0,o.r<0?o.r=0:o.r>255&&(o.r=255),s!==o.r&&({r:s}=o,m=!0);break;case`g`:if(g)return;h=!0,o.g=i&&i.g&&i.g|0||i&&i|0||0,o.g<0?o.g=0:o.g>255&&(o.g=255),c!==o.g&&({g:c}=o,m=!0);break;case`b`:if(g)return;h=!0,o.b=i&&i.b&&i.b|0||i&&i|0||0,o.b<0?o.b=0:o.b>255&&(o.b=255),l!==o.b&&({b:l}=o,m=!0);break;case`a`:o.a=i&&!Q(i.a)?i.a|0:i|0,o.a<0?o.a=0:o.a>255&&(o.a=255),u!==o.a&&({a:u}=o,m=!0);break;case`h`:if(h)return;g=!0,o.h=i&&i.h&&i.h|0||i&&i|0||0,o.h<0?o.h=0:o.h>360&&(o.h=360),d!==o.h&&({h:d}=o,m=!0);break;case`s`:if(h)return;g=!0,o.s=Q(i.s)?i|0:i.s|0,o.s<0?o.s=0:o.s>100&&(o.s=100),f!==o.s&&({s:f}=o,m=!0);break;case`v`:if(h)return;g=!0,o.v=Q(i.v)?i|0:i.v|0,o.v<0?o.v=0:o.v>100&&(o.v=100),p!==o.v&&({v:p}=o,m=!0)}}),m){if(h){s||=0,c||=0,l||=0;let e=Sr.rgbToHsv({r:s,g:c,b:l});({h:d,s:f,v:p}=e)}else if(g){d||=0,f=Q(f)?100:f,p=Q(p)?100:p;let e=Sr.hsvToRgb({h:d,s:f,v:p});({r:s,g:c,b:l}=e)}u=Q(u)?255:u,n.call(t,a||t)}break}}}function i(e){typeof e==`function`&&m.push(e)}function a(e){if(typeof e!=`function`)return;let t;for(;t=m.includes(e);)m.splice(t,1)}function o(){m=null}let s,c,l,u,d,f,p,m=[];Object.assign(t,{val:r,bind:i,unbind:a,destroy:o}),e&&(Q(e.ahex)?Q(e.hex)?!Q(e.r)&&!Q(e.g)&&!Q(e.b)?r(`rgb`+(Q(e.a)?``:`a`),e):Q(e.h)||Q(e.s)||Q(e.v)||r(`hsv`+(Q(e.a)?``:`a`),e):r((Q(e.a)?``:`a`)+`hex`,Q(e.a)?e:{ahex:e.hex+Sr.intToHex(e.a)}):r(`ahex`,e))},ColorMethods:{hexToRgba(e){if(e===``||e===`none`)return{r:null,g:null,b:null,a:null};e=this.validateHex(e);let t=`00`,n=`00`,r=`00`,i=`255`;return e.length===6&&(e+=`ff`),e.length>6?(t=e.substring(0,2),n=e.substring(2,4),r=e.substring(4,6),i=e.substring(6,e.length)):(e.length>4&&(t=e.substring(4,e.length),e=e.substring(0,4)),e.length>2&&(n=e.substring(2,e.length),e=e.substring(0,2)),e.length>0&&(r=e.substring(0,e.length))),{r:this.hexToInt(t),g:this.hexToInt(n),b:this.hexToInt(r),a:this.hexToInt(i)}},validateHex(e){return e=e.toLowerCase().replace(/[^a-f\d]/g,``),e.length>8&&(e=e.substring(0,8)),e},rgbaToHex(e){return this.intToHex(e.r)+this.intToHex(e.g)+this.intToHex(e.b)+this.intToHex(e.a)},intToHex(e){let t=(e|0).toString(16);return t.length===1&&(t=`0`+t),t.toLowerCase()},hexToInt(e){return Number.parseInt(e,16)},rgbToHsv(e){let t=e.r/255,n=e.g/255,r=e.b/255,i={h:0,s:0,v:0},a=0,o=0;t>=n&&t>=r?(o=t,a=n>r?r:n):n>=r&&n>=t?(o=n,a=t>r?r:t):(o=r,a=n>t?t:n),i.v=o,i.s=o?(o-a)/o:0;let s;return i.s?(s=o-a,i.h=t===o?(n-r)/s:n===o?2+(r-t)/s:4+(t-n)/s,i.h=Number.parseInt(i.h*60),i.h<0&&(i.h+=360)):i.h=0,i.s=i.s*100|0,i.v=i.v*100|0,i},hsvToRgb(e){let t={r:0,g:0,b:0,a:100},{h:n,s:r,v:i}=e;if(r===0)t.r=t.g=t.b=i===0?0:i*255/100|0;else{n===360&&(n=0),n/=60,r/=100,i/=100;let e=n|0,a=n-e,o=i*(1-r),s=i*(1-r*a),c=i*(1-r*(1-a));switch(e){case 0:t.r=i,t.g=c,t.b=o;break;case 1:t.r=s,t.g=i,t.b=o;break;case 2:t.r=o,t.g=i,t.b=c;break;case 3:t.r=o,t.g=s,t.b=i;break;case 4:t.r=c,t.g=o,t.b=i;break;case 5:t.r=i,t.g=o,t.b=s}t.r=t.r*255|0,t.g=t.g*255|0,t.b=t.b*255|0}return t}}};function Cr(e,t,n,r,i,a){let o=_r({},wr);o=_r(o,t);let s=e,c=o;if(s.nodeName.toLowerCase()===`input`&&(Object.assign(c,{window:{bindToInput:!0,expandable:!0,input:s}}),s.value===``?(c.color.active=new $({hex:null}),c.color.current=new $({hex:null})):Sr.validateHex(s.value)&&(c.color.active=new $({hex:s.value,a:c.color.active.val(`a`)}),c.color.current=new $({hex:s.value,a:c.color.active.val(`a`)}))),c.window.expandable){let e=document.createElement(`span`);e.classList.add(`jPicker`),e.innerHTML=`<span class="Icon" id="jq-ae-Icon">
      <span class="Color" id="jq-ae-Color">&nbsp;</span>
      <span class="Alpha" id="jq-ae-Alpha">&nbsp;</span>
      <span class="Image" id="jq-ae-Image" title="${a.t(`config.open_color_picker`)}">&nbsp;</span>
      <span class="Container" id="Container">&nbsp;</span>
    </span>`,s.insertAdjacentElement(`afterend`,e)}else c.window.liveUpdate=!1;let l=Number.parseFloat(navigator.appVersion.split(`MSIE`)[1])<7&&document.body.filters;function u(e){let{active:t}=j,n=t.val(`hex`),r,i;switch(c.color.mode=e,e){case`h`:if(setTimeout(function(){v.call(s,P,`transparent`),b.call(s,I,0),x.call(s,I,100),b.call(s,L,260),x.call(s,L,100),v.call(s,F,`transparent`),b.call(s,R,0),x.call(s,R,100),b.call(s,z,260),x.call(s,z,100),b.call(s,B,260),x.call(s,B,100),b.call(s,V,260),x.call(s,V,100),b.call(s,U,260),x.call(s,U,100)},0),W.range(`all`,{minX:0,maxX:100,minY:0,maxY:100}),G.range(`rangeY`,{minY:0,maxY:360}),Q(t.val(`ahex`)))break;W.val(`xy`,{x:t.val(`s`),y:100-t.val(`v`)},W),G.val(`y`,360-t.val(`h`),G);break;case`s`:if(setTimeout(function(){v.call(s,P,`transparent`),b.call(s,I,-260),b.call(s,L,-520),b.call(s,R,-260),b.call(s,z,-520),b.call(s,U,260),x.call(s,U,100)},0),W.range(`all`,{minX:0,maxX:360,minY:0,maxY:100}),G.range(`rangeY`,{minY:0,maxY:100}),Q(t.val(`ahex`)))break;W.val(`xy`,{x:t.val(`h`),y:100-t.val(`v`)},W),G.val(`y`,100-t.val(`s`),G);break;case`v`:if(setTimeout(function(){v.call(s,P,`000000`),b.call(s,I,-780),b.call(s,L,260),v.call(s,F,n),b.call(s,R,-520),b.call(s,z,260),x.call(s,z,100),b.call(s,U,260),x.call(s,U,100)},0),W.range(`all`,{minX:0,maxX:360,minY:0,maxY:100}),G.range(`rangeY`,{minY:0,maxY:100}),Q(t.val(`ahex`)))break;W.val(`xy`,{x:t.val(`h`),y:100-t.val(`s`)},W),G.val(`y`,100-t.val(`v`),G);break;case`r`:if(r=-1040,i=-780,W.range(`all`,{minX:0,maxX:255,minY:0,maxY:255}),G.range(`rangeY`,{minY:0,maxY:255}),Q(t.val(`ahex`)))break;W.val(`xy`,{x:t.val(`b`),y:255-t.val(`g`)},W),G.val(`y`,255-t.val(`r`),G);break;case`g`:if(r=-1560,i=-1820,W.range(`all`,{minX:0,maxX:255,minY:0,maxY:255}),G.range(`rangeY`,{minY:0,maxY:255}),Q(t.val(`ahex`)))break;W.val(`xy`,{x:t.val(`b`),y:255-t.val(`r`)},W),G.val(`y`,255-t.val(`g`),G);break;case`b`:if(r=-2080,i=-2860,W.range(`all`,{minX:0,maxX:255,minY:0,maxY:255}),G.range(`rangeY`,{minY:0,maxY:255}),Q(t.val(`ahex`)))break;W.val(`xy`,{x:t.val(`r`),y:255-t.val(`g`)},W),G.val(`y`,255-t.val(`b`),G);break;case`a`:if(setTimeout(function(){v.call(s,P,`transparent`),b.call(s,I,-260),b.call(s,L,-520),b.call(s,R,260),b.call(s,z,260),x.call(s,z,100),b.call(s,U,0),x.call(s,U,100)},0),W.range(`all`,{minX:0,maxX:360,minY:0,maxY:100}),G.range(`rangeY`,{minY:0,maxY:255}),Q(t.val(`ahex`)))break;W.val(`xy`,{x:t.val(`h`),y:100-t.val(`v`)},W),G.val(`y`,255-t.val(`a`),G);break;default:throw Error(`Invalid Mode`)}switch(e){case`h`:break;case`s`:case`v`:case`a`:setTimeout(function(){x.call(s,I,100),x.call(s,R,100),b.call(s,B,260),x.call(s,B,100),b.call(s,V,260),x.call(s,V,100)},0);break;case`r`:case`g`:case`b`:setTimeout(function(){v.call(s,P,`transparent`),v.call(s,F,`transparent`),x.call(s,R,100),x.call(s,I,100),b.call(s,I,r),b.call(s,L,r-260),b.call(s,R,i-780),b.call(s,z,i-520),b.call(s,B,i),b.call(s,V,i-260),b.call(s,U,260),x.call(s,U,100)},0)}Q(t.val(`ahex`))||d.call(s,t)}function d(e,t){(Q(t)||t!==G&&t!==W)&&m.call(s,e,t),setTimeout(function(){h.call(s,e),g.call(s,e),_.call(s,e)},0)}function f(e,t){let{active:n}=j;if(t!==W&&Q(n.val()))return;let r=e.val(`all`);switch(c.color.mode){case`h`:n.val(`sv`,{s:r.x,v:100-r.y},t);break;case`s`:case`a`:n.val(`hv`,{h:r.x,v:100-r.y},t);break;case`v`:n.val(`hs`,{h:r.x,s:100-r.y},t);break;case`r`:n.val(`gb`,{g:255-r.y,b:r.x},t);break;case`g`:n.val(`rb`,{r:255-r.y,b:r.x},t);break;case`b`:n.val(`rg`,{r:r.x,g:255-r.y},t)}}function p(e,t){let{active:n}=j;if(!(t!==G&&Q(n.val())))switch(c.color.mode){case`h`:n.val(`h`,{h:360-e.val(`y`)},t);break;case`s`:n.val(`s`,{s:100-e.val(`y`)},t);break;case`v`:n.val(`v`,{v:100-e.val(`y`)},t);break;case`r`:n.val(`r`,{r:255-e.val(`y`)},t);break;case`g`:n.val(`g`,{g:255-e.val(`y`)},t);break;case`b`:n.val(`b`,{b:255-e.val(`y`)},t);break;case`a`:n.val(`a`,255-e.val(`y`),t)}}function m(e,t){if(t!==W)switch(c.color.mode){case`h`:{let n=e.val(`sv`);W.val(`xy`,{x:Q(n)?100:n.s,y:100-(Q(n)?100:n.v)},t);break}case`s`:case`a`:{let n=e.val(`hv`);W.val(`xy`,{x:n&&n.h||0,y:100-(Q(n)?100:n.v)},t);break}case`v`:{let n=e.val(`hs`);W.val(`xy`,{x:n&&n.h||0,y:100-(Q(n)?100:n.s)},t);break}case`r`:{let n=e.val(`bg`);W.val(`xy`,{x:n&&n.b||0,y:255-(n&&n.g||0)},t);break}case`g`:{let n=e.val(`br`);W.val(`xy`,{x:n&&n.b||0,y:255-(n&&n.r||0)},t);break}case`b`:{let n=e.val(`rg`);W.val(`xy`,{x:n&&n.r||0,y:255-(n&&n.g||0)},t);break}}if(t!==G)switch(c.color.mode){case`h`:G.val(`y`,360-(e.val(`h`)||0),t);break;case`s`:{let n=e.val(`s`);G.val(`y`,100-(Q(n)?100:n),t);break}case`v`:{let n=e.val(`v`);G.val(`y`,100-(Q(n)?100:n),t);break}case`r`:G.val(`y`,255-(e.val(`r`)||0),t);break;case`g`:G.val(`y`,255-(e.val(`g`)||0),t);break;case`b`:G.val(`y`,255-(e.val(`b`)||0),t);break;case`a`:{let n=e.val(`a`);G.val(`y`,255-(Q(n)?255:n),t);break}}}function h(e){try{let t=e.val(`all`);me.style.backgroundColor=t&&`#`+t.hex||`transparent`,x.call(s,me,t&&Z(t.a*100/255,4)||0)}catch{}}function g(e){switch(c.color.mode){case`h`:v.call(s,P,new $({h:e.val(`h`)||0,s:100,v:100}).val(`hex`));break;case`s`:case`a`:{let t=e.val(`s`);x.call(s,L,100-(Q(t)?100:t));break}case`v`:{let t=e.val(`v`);x.call(s,I,Q(t)?100:t);break}case`r`:x.call(s,L,Z((e.val(`r`)||0)/255*100,4));break;case`g`:x.call(s,L,Z((e.val(`g`)||0)/255*100,4));break;case`b`:x.call(s,L,Z((e.val(`b`)||0)/255*100))}let t=e.val(`a`);x.call(s,fe,Z((255-(t||0))*100/255,4))}function _(e){switch(c.color.mode){case`h`:{let t=e.val(`a`);x.call(s,H,Z((255-(t||0))*100/255,4));break}case`s`:{let t=e.val(`hva`),n=new $({h:t&&t.h||0,s:100,v:Q(t)?100:t.v});v.call(s,F,n.val(`hex`)),x.call(s,z,100-(Q(t)?100:t.v)),x.call(s,H,Z((255-(t&&t.a||0))*100/255,4));break}case`v`:{let t=e.val(`hsa`),n=new $({h:t&&t.h||0,s:Q(t)?100:t.s,v:100});v.call(s,F,n.val(`hex`)),x.call(s,H,Z((255-(t&&t.a||0))*100/255,4));break}case`r`:case`g`:case`b`:{let t=e.val(`rgba`),n=0,r=0;c.color.mode===`r`?(n=t&&t.b||0,r=t&&t.g||0):c.color.mode===`g`?(n=t&&t.b||0,r=t&&t.r||0):c.color.mode===`b`&&(n=t&&t.r||0,r=t&&t.g||0);let i=r>n?n:r;x.call(s,z,n>r?Z((n-r)/(255-r)*100,4):0),x.call(s,B,r>n?Z((r-n)/(255-n)*100,4):0),x.call(s,V,Z(i/255*100,4)),x.call(s,H,Z((255-(t&&t.a||0))*100/255,4));break}case`a`:{let t=e.val(`a`);v.call(s,F,e.val(`hex`)||`000000`),x.call(s,H,Q(t)?100:0),x.call(s,U,Q(t)?0:100);break}}}function v(e,t){e.style.backgroundColor=t&&t.length===6&&`#`+t||`transparent`}function y(e,t){l&&(t.includes(`AlphaBar.png`)||t.includes(`Bars.png`)||t.includes(`Maps.png`))?(e.setAttribute(`pngSrc`,t),e.style.backgroundImage=`none`,e.style.filter=`progid:DXImageTransform.Microsoft.AlphaImageLoader(src='`+t+`', sizingMethod='scale')`):e.style.backgroundImage=`url('`+t+`')`}function b(e,t){e.style.top=t+`px`}function x(e,t){if(e.style.visibility=t>0?`visible`:`hidden`,t>0&&t<100){if(l){let n=e.getAttribute(`pngSrc`);!Q(n)&&(n.includes(`AlphaBar.png`)||n.includes(`Bars.png`)||n.includes(`Maps.png`))?e.style.filter=`progid:DXImageTransform.Microsoft.AlphaImageLoader(src='`+n+`', sizingMethod='scale') progid:DXImageTransform.Microsoft.Alpha(opacity=`+t+`)`:e.style.opacity=Z(t/100,4)}else e.style.opacity=Z(t/100,4)}else if(t===0||t===100){if(l){let t=e.getAttribute(`pngSrc`);!Q(t)&&(t.includes(`AlphaBar.png`)||t.includes(`Bars.png`)||t.includes(`Maps.png`))?e.style.filter=`progid:DXImageTransform.Microsoft.AlphaImageLoader(src='`+t+`', sizingMethod='scale')`:e.style.opacity=``}else e.style.opacity=``}}function S(){j.active.val(`ahex`,j.current.val(`ahex`))}function C(){j.current.val(`ahex`,j.active.val(`ahex`))}function w(e){let t=s.querySelectorAll(`input[type="radio"]:checked`);for(let n of t)n.value!==e.target.value&&(n.checked=!1);u.call(s,e.target.value)}function T(){S.call(s)}function E(){S.call(s),c.window.expandable&&oe.call(s),typeof i==`function`&&i.call(s,j.active,K)}function D(){C.call(s),c.window.expandable&&oe.call(s),typeof n==`function`&&n.call(s,j.active,ge)}function O(){ae.call(s)}function ee(e){let t=e.val(`hex`);he.style.backgroundColor=t&&`#`+t||`transparent`,x.call(s,he,Z((e.val(`a`)||0)*100/255,4))}function te(e){let t=e.val(`hex`),n=e.val(`va`);ve.style.backgroundColor=t&&`#`+t||`transparent`,x.call(s,q,Z((255-(n&&n.a||0))*100/255,4)),c.window.bindToInput&&c.window.updateInputColor&&(c.window.input.style.backgroundColor=t&&`#`+t||`transparent`,c.window.input.style.color=Q(n)||n.v>75?`#000000`:`#ffffff`)}function ne(e){le=Number.parseInt(N.style.left),M=Number.parseInt(N.style.top),ue=e.pageX,de=e.pageY,document.addEventListener(`mousemove`,re),document.addEventListener(`mouseup`,ie),e.preventDefault()}function re(e){if(N.style.left=le-(ue-e.pageX)+`px`,N.style.top=M-(de-e.pageY)+`px`,c.window.expandable){let e=N.previousElementSibling;e.style.left=N.style.left,e.style.top=N.style.top}return e.stopPropagation(),e.preventDefault(),!1}function ie(e){return document.removeEventListener(`mousemove`,re),document.removeEventListener(`mouseup`,ie),e.stopPropagation(),e.preventDefault(),!1}function k(e){return e.preventDefault(),e.stopPropagation(),j.active.val(`ahex`,e.target.getAttribute(`title`)||null,e.target),!1}function ae(){j.current.val(`ahex`,j.active.val(`ahex`));function e(){if(!c.window.expandable)return;let e=N.querySelector(`#jPicker-table`);N.insertAdjacentElement(`beforebegin`,document.createElement(`iframe`));let t=N.previousElementSibling;t.style.width=parseFloat(getComputedStyle(e,null).width.replace(`px`,``)),t.style.height=parseFloat(getComputedStyle(N,null).height.replace(`px`,``)),t.style.opacity=0,t.style.position=`absolute`,t.style.left=getComputedStyle(N,null).getPropertyValue(`left`),t.style.top=getComputedStyle(N,null).getPropertyValue(`top`)}c.window.expandable&&(N.style.zIndex=20),N.style.display=`block`,e()}function oe(){function e(){c.window.expandable&&(N.style.zIndex=10),c.window.expandable&&N.prev().remove()}N.style.display=`none`,e()}function se(){let e=s.nextElementSibling,t=c.window,n=t.expandable?e.querySelector(`#Container`):null;N=t.expandable?document.createElement(`div`):s,N.classList.add(`jPicker`),N.classList.add(`Container`),t.expandable&&(N.style.display=`none`),N.onselectstart=function(e){return e.target.nodeName.toLowerCase()===`input`};let i=j.active.val(`all`);t.alphaPrecision<0?t.alphaPrecision=0:t.alphaPrecision>2&&(t.alphaPrecision=2),[`fill_color`,`stroke_color`].forEach(e=>{let t=document.querySelector(`se-colorpicker#`+e).shadowRoot.querySelector(`table`);t&&t.remove()});let o=`<table class="jPicker" id="jPicker-table" cellpadding="0" cellspacing="0">
      <tbody>
        ${t.expandable?`<tr><td class="Move" colspan="5">&nbsp;</td></tr>`:``}
        <tr>
          <td rowspan="9"><h2 class="Title">${t.title||`config.jpicker_title`}</h2><div class="Map" id="Map"><span class="Map1" id="MMap1">&nbsp;</span><span class="Map2" id="MMap2">&nbsp;</span><span class="Map3" id="MMap3">&nbsp;</span><img src="${A.clientPath+A.colorMap.arrow.file}" class="Arrow"/></div></td>
          <td rowspan="9"><div class="Bar" id="Bar"><span class="Map1" id="Map1">&nbsp;</span><span class="Map2" id="Map2">&nbsp;</span><span class="Map3" id="Map3">&nbsp;</span><span class="Map4" id="Map4">&nbsp;</span><span class="Map5" id="Map5">&nbsp;</span><span class="Map6" id="Map6">&nbsp;</span><img src="${A.clientPath+A.colorBar.arrow.file}" class="Arrow"/></div></td>
          <td colspan="2" class="Preview" id="Preview">${a.t(`config.jpicker_new_color`)}<div id="preview-div"><span class="Active" id="Active" title="${a.t(`config.jpicker_tooltip_colors_new_color`)}">&nbsp;</span><span class="Current" id="Current" title="${a.t(`config.jpicker_tooltip_colors_current_color`)}">&nbsp;</span></div>${a.t(`config.jpicker_current_color`)}</td>
          <td rowspan="9" class="Button" id="Button"><input type="button" class="Ok" id="Ok" value="${a.t(`common.ok`)}" title="${a.t(`config.jpicker_tooltip_buttons_ok`)}"/><input type="button" class="Cancel" id="Cancel" value="${a.t(`common.cancel`)}" title="${a.t(`config.jpicker_tooltip_buttons_cancel`)}"/><hr/><div class="Grid" id="Grid"></div></td>
        </tr>
        <tr class="Hue">
          <td class="Radio"><label title="${a.t(`config.jpicker_tooltip_hue_radio`)}"><input type="radio" value="h"${c.color.mode===`h`?` checked="checked"`:``}/>H:</label></td>
          <td class="Text"><input type="text" maxlength="3" value="${i?i.h:``}" title="${a.t(`config.jpicker_tooltip_hue_textbox`)}"/>&nbsp;&deg;</td>
        </tr>
        <tr class="Saturation">
          <td class="Radio"><label title="${a.t(`config.jpicker_tooltip_saturation_radio`)}"><input type="radio" value="s"${c.color.mode===`s`?` checked="checked"`:``}/>S:</label></td>
          <td class="Text"><input type="text" maxlength="3" value="${i?i.s:``}" title="${a.t(`config.jpicker_tooltip_saturation_textbox`)}"/>&nbsp;%</td>
        </tr>
        <tr class="Value">
          <td class="Radio"><label title="${a.t(`config.jpicker_tooltip_value_radio`)}"><input type="radio" value="v"${c.color.mode===`v`?` checked="checked"`:``}/>V:</label><br/><br/></td>
          <td class="Text"><input type="text" maxlength="3" value="${i?i.v:``}" title="${a.t(`config.jpicker_tooltip_value_textbox`)}"/>&nbsp;%<br/><br/></td>
        </tr>
        <tr class="Red">
          <td class="Radio"><label title="${a.t(`config.jpicker_tooltip_red_radio`)}"><input type="radio" value="r"${c.color.mode===`r`?` checked="checked"`:``}/>R:</label></td>
          <td class="Text"><input type="text" maxlength="3" value="${i?i.r:``}" title="${a.t(`config.jpicker_tooltip_red_textbox`)}"/></td>
        </tr>
        <tr class="Green">
          <td class="Radio"><label title="${a.t(`config.jpicker_tooltip_green_radio`)}"><input type="radio" value="g"${c.color.mode===`g`?` checked="checked"`:``}/>G:</label></td>
          <td class="Text"><input type="text" maxlength="3" value="${i?i.g:``}" title="${a.t(`config.jpicker_tooltip_green_textbox`)}"/></td>
        </tr>
        <tr class="Blue">
          <td class="Radio"><label title="${a.t(`config.jpicker_tooltip_blue_radio`)}"><input type="radio" value="b"${c.color.mode===`b`?` checked="checked"`:``}/>B:</label></td>
          <td class="Text"><input type="text" maxlength="3" value="${i?i.b:``}" title="${a.t(`config.jpicker_tooltip_blue_textbox`)}"/></td>
        </tr>
        <tr class="Alpha">
          <td class="Radio">${t.alphaSupport?`<label title="${a.t(`config.jpicker_tooltip_alpha_radio`)}"><input type="radio" value="a"${c.color.mode===`a`?` checked="checked"`:``}/>A:</label>`:`&nbsp;`}</td>
          <td class="Text">${t.alphaSupport?`<input type="text" maxlength="${3+t.alphaPrecision}" value="${i?Z(i.a*100/255,t.alphaPrecision):``}" title="${a.t(`config.jpicker_tooltip_alpha_textbox`)}"/>&nbsp;%`:`&nbsp;`}</td>
        </tr>
        <tr class="Hex">
          <td colspan="2" class="Text"><label title="${a.t(`config.jpicker_tooltip_hex_textbox`)}">#:<input type="text" maxlength="6" class="Hex" value="${i?i.hex:``}"/></label>${t.alphaSupport?`<input type="text" maxlength="2" class="AHex" value="${i?i.ahex.substring(6):``}" title="${a.t(`config.jpicker_tooltip_hex_alpha`)}"/></td>`:`&nbsp;`}
        </tr>
      </tbody></table>`;if(t.expandable){N.innerHTML=o,s.querySelectorAll(`div.jPicker.Container`).length?s.querySelector(`div.jPicker.Container:last`).insertAdjacentElement(`afterend`,N):document.body.insertBefore(N,document.body.firstChild),N.addEventListener(`mousedown`,function(){N.style.zIndex=20});let e=hr(n);N.style.position=`absolute`,N.style.left=t.position.x===`left`?e.left-530-(t.position.y===`center`?25:0)+`px`:t.position.x===`center`?e.left-260+`px`:t.position.x===`right`?e.left-10+(t.position.y===`center`?25:0)+`px`:t.position.x===`screenCenter`?(document.width>>1)-260+`px`:e.left+Number.parseInt(t.position.x)+`px`,N.style.top=t.position.y===`top`?e.top-312+`px`:t.position.y===`center`?e.top-156+`px`:t.position.y===`bottom`?e.top+25+`px`:e.top+Number.parseInt(t.position.y)+`px`}else{N=s;let e=N.querySelector(`#jPicker-table`);e&&e.remove();let t=document.createElement(`div`);for(t.innerHTML=o;t.children.length>0;)N.appendChild(t.children[0])}let l=N.querySelector(`tbody`);P=l.querySelector(`#Map`),F=l.querySelector(`#Bar`),I=P.querySelector(`#MMap1`),L=P.querySelector(`#MMap2`),fe=P.querySelector(`#MMap3`),R=F.querySelector(`#Map1`),z=F.querySelector(`#Map2`),B=F.querySelector(`#Map3`),V=F.querySelector(`#Map4`),H=F.querySelector(`#Map5`),U=F.querySelector(`#Map6`),W=new br(P,{map:{width:A.colorMap.width,height:A.colorMap.height},arrow:{image:A.clientPath+A.colorMap.arrow.file,width:A.colorMap.arrow.width,height:A.colorMap.arrow.height}}),W.bind(f),G=new br(F,{map:{width:A.colorBar.width,height:A.colorBar.height},arrow:{image:A.clientPath+A.colorBar.arrow.file,width:A.colorBar.arrow.width,height:A.colorBar.arrow.height}}),G.bind(p),pe=new mr(l,j.active,t.expandable&&t.bindToInput?t.input:null,t.alphaPrecision);let m=i?i.hex:null,h=l.querySelector(`#Preview`),g=l.querySelector(`#Button`);me=h.querySelector(`#Active`),me.style.backgroundColor=m?`#`+m:`transparent`,he=h.querySelector(`#Current`),he.style.backgroundColor=m?`#`+m:`transparent`,svgEditor.$click(he,T),x.call(s,he,Z(j.current.val(`a`)*100/255,4)),ge=g.querySelector(`#Ok`),svgEditor.$click(ge,D),K=g.querySelector(`#Cancel`),svgEditor.$click(K,E),_e=g.querySelector(`#Grid`),setTimeout(function(){y.call(s,I,A.clientPath+`Maps.png`),y.call(s,L,A.clientPath+`Maps.png`),y.call(s,fe,A.clientPath+`map-opacity.png`),y.call(s,R,A.clientPath+`Bars.png`),y.call(s,z,A.clientPath+`Bars.png`),y.call(s,B,A.clientPath+`Bars.png`),y.call(s,V,A.clientPath+`Bars.png`),y.call(s,H,A.clientPath+`bar-opacity.png`),y.call(s,U,A.clientPath+`AlphaBar.png`),y.call(s,h.querySelector(`#preview-div`),A.clientPath+`preview-opacity.png`)},0);let _=l.querySelectorAll(`td.Radio input`);for(let e of _)svgEditor.$click(e,w);if(j.quickList&&j.quickList.length>0){let e=``;for(let n=0;n<j.quickList.length;n++){(typeof j.quickList[n]).toString().toLowerCase()===`string`&&(j.quickList[n]=new $({hex:j.quickList[n]}));let r=j.quickList[n].val(`a`),i=j.quickList[n].val(`ahex`);!t.alphaSupport&&i&&(i=i.substring(0,6)+`ff`);let a=j.quickList[n].val(`hex`);i||=`00000000`,e+=`<span class="QuickColor"`+(` title="#`+i+`"`)+` style="background-color:`+(a&&`#`+a||``)+`;`+(a?``:`background-image:url(`+A.clientPath+`NoColor.png)`)+(t.alphaSupport&&r&&r<255?`;opacity:`+Z(r/255,4)+`;filter:Alpha(opacity=`+Z(r/2.55,4)+`)`:``)+`">&nbsp;</span>`}y.call(s,_e,A.clientPath+`bar-opacity.png`);let n=document.createElement(`div`);for(n.innerHTML=e;n.children.length>0;)_e.appendChild(n.children[0]);let r=_e.querySelectorAll(`.QuickColor`);for(let e of r)svgEditor.$click(e,k)}u.call(s,c.color.mode),j.active.bind(d),typeof r==`function`&&j.active.bind(r),j.current.bind(ee),t.expandable?(s.icon=n.parentNode,ve=s.icon.querySelector(`.Color`),ve.style.backgroundColor=m&&`#`+m||`transparent`,q=s.icon.querySelector(`.Alpha`),y.call(s,q,A.clientPath+`bar-opacity.png`),x.call(s,q,Z((255-(i?i.a:0))*100/255,4)),ye=s.icon.querySelector(`.Image`),ye.style.backgroundImage=`url('`+A.clientPath+A.picker.file+`')`,svgEditor.$click(ye,O),t.bindToInput&&t.updateInputColor&&(t.input.style.backgroundColor=m&&`#`+m||`transparent`,t.input.style.color=Q(i)||i.v>75?`#000000`:`#ffffff`),be=l.querySelector(`.Move`),be.addEventListener(`mousedown`,ne),j.active.bind(te)):ae.call(s)}function ce(){let e=N.querySelectorAll(`td.Radio input`);for(let t of e)t.removeEventListener(`click`,w);he.removeEventListener(`click`,T),K.removeEventListener(`click`,E),ge.removeEventListener(`click`,D),c.window.expandable&&(ye.removeEventListener(`click`,O),be.removeEventListener(`mousedown`,ne),s.icon=null);let t=N.querySelectorAll(`.QuickColor`);for(let e of t)e.removeEventListener(`click`,k);P=null,F=null,I=null,L=null,fe=null,R=null,z=null,B=null,V=null,H=null,U=null,W.destroy(),W=null,G.destroy(),G=null,pe.destroy(),pe=null,me=null,he=null,ge=null,K=null,_e=null,n=null,i=null,r=null,N.html(``);for(let e=0;e<xr.length;e++)xr[e]===s&&(xr.splice(e,1),e--)}let{images:A}=c,j={active:(typeof c.color.active).toString().toLowerCase()===`string`?new $({ahex:!c.window.alphaSupport&&c.color.active?c.color.active.substring(0,6)+`ff`:c.color.active}):new $({ahex:!c.window.alphaSupport&&c.color.active.val(`ahex`)?c.color.active.val(`ahex`).substring(0,6)+`ff`:c.color.active.val(`ahex`)}),current:(typeof c.color.active).toString().toLowerCase()===`string`?new $({ahex:!c.window.alphaSupport&&c.color.active?c.color.active.substring(0,6)+`ff`:c.color.active}):new $({ahex:!c.window.alphaSupport&&c.color.active.val(`ahex`)?c.color.active.val(`ahex`).substring(0,6)+`ff`:c.color.active.val(`ahex`)}),quickList:c.color.quickList};typeof n!=`function`&&(n=null),typeof r!=`function`&&(r=null),typeof i!=`function`&&(i=null);let le=null,M=null,ue=null,de=null,N=null,P=null,F=null,I=null,L=null,fe=null,R=null,z=null,B=null,V=null,H=null,U=null,W=null,G=null,pe=null,me=null,he=null,ge=null,K=null,_e=null,ve=null,q=null,ye=null,be=null;Object.assign(s,{commitCallback:n,liveCallback:r,cancelCallback:i,color:j,show:ae,hide:oe,destroy:ce}),xr.push(s),setTimeout(function(){se.call(s)},0)}var wr={window:{title:null,effects:{type:`slide`,speed:{show:`slow`,hide:`fast`}},position:{x:`screenCenter`,y:`top`},expandable:!1,liveUpdate:!0,alphaSupport:!1,alphaPrecision:0,updateInputColor:!0},color:{mode:`h`,active:new $({ahex:`#ffcc00ff`}),quickList:[new $({h:360,s:33,v:100}),new $({h:360,s:66,v:100}),new $({h:360,s:100,v:100}),new $({h:360,s:100,v:75}),new $({h:360,s:100,v:50}),new $({h:180,s:0,v:100}),new $({h:30,s:33,v:100}),new $({h:30,s:66,v:100}),new $({h:30,s:100,v:100}),new $({h:30,s:100,v:75}),new $({h:30,s:100,v:50}),new $({h:180,s:0,v:90}),new $({h:60,s:33,v:100}),new $({h:60,s:66,v:100}),new $({h:60,s:100,v:100}),new $({h:60,s:100,v:75}),new $({h:60,s:100,v:50}),new $({h:180,s:0,v:80}),new $({h:90,s:33,v:100}),new $({h:90,s:66,v:100}),new $({h:90,s:100,v:100}),new $({h:90,s:100,v:75}),new $({h:90,s:100,v:50}),new $({h:180,s:0,v:70}),new $({h:120,s:33,v:100}),new $({h:120,s:66,v:100}),new $({h:120,s:100,v:100}),new $({h:120,s:100,v:75}),new $({h:120,s:100,v:50}),new $({h:180,s:0,v:60}),new $({h:150,s:33,v:100}),new $({h:150,s:66,v:100}),new $({h:150,s:100,v:100}),new $({h:150,s:100,v:75}),new $({h:150,s:100,v:50}),new $({h:180,s:0,v:50}),new $({h:180,s:33,v:100}),new $({h:180,s:66,v:100}),new $({h:180,s:100,v:100}),new $({h:180,s:100,v:75}),new $({h:180,s:100,v:50}),new $({h:180,s:0,v:40}),new $({h:210,s:33,v:100}),new $({h:210,s:66,v:100}),new $({h:210,s:100,v:100}),new $({h:210,s:100,v:75}),new $({h:210,s:100,v:50}),new $({h:180,s:0,v:30}),new $({h:240,s:33,v:100}),new $({h:240,s:66,v:100}),new $({h:240,s:100,v:100}),new $({h:240,s:100,v:75}),new $({h:240,s:100,v:50}),new $({h:180,s:0,v:20}),new $({h:270,s:33,v:100}),new $({h:270,s:66,v:100}),new $({h:270,s:100,v:100}),new $({h:270,s:100,v:75}),new $({h:270,s:100,v:50}),new $({h:180,s:0,v:10}),new $({h:300,s:33,v:100}),new $({h:300,s:66,v:100}),new $({h:300,s:100,v:100}),new $({h:300,s:100,v:75}),new $({h:300,s:100,v:50}),new $({h:180,s:0,v:0}),new $({h:330,s:33,v:100}),new $({h:330,s:66,v:100}),new $({h:330,s:100,v:100}),new $({h:330,s:100,v:75}),new $({h:330,s:100,v:50}),new $]},images:{clientPath:`/jPicker/images/`,colorMap:{width:256,height:256,arrow:{file:`mappoint.gif`,width:15,height:15}},colorBar:{width:20,height:256,arrow:{file:`rangearrows.gif`,width:20,height:7}},picker:{file:`picker.gif`,width:25,height:24}}},Tr={svg:`http://www.w3.org/2000/svg`,xlink:`http://www.w3.org/1999/xlink`};window.console||(window.console={log(){},dir(){}});var Er={Paint:R.Paint},Dr={paint:new Er.Paint,window:{pickerTitle:`Drag markers to pick a paint`},images:{clientPath:`images/`},newstop:`inverse`},Or=navigator.userAgent.includes(`Gecko/`);function kr(e,t){Or?Object.entries(t).forEach(([t,n])=>{e.setAttribute(t,n)}):Object.entries(t).forEach(([t,n])=>{let r=e[t];r?.constructor===`SVGLength`?r.baseVal.value=n:e.setAttribute(t,n)})}function Ar(e,t,n){let r=document.createElementNS(Tr.svg,e);return kr(r,t),n&&n.append(r),r}function jr(e,t,n,r,i){let a=e,o=Object.assign({},Dr,t||{}),s=a.getAttribute(`id`),c=`#`+a.getAttribute(`id`)+` `;if(!c){alert(`Container element must have an id attribute to maintain unique id strings for sub-elements.`);return}let l=function(){switch(a.paint.type){case`radialGradient`:a.paint.linearGradient=null;break;case`linearGradient`:a.paint.radialGradient=null;break;case`solidColor`:a.paint.radialGradient=a.paint.linearGradient=null}typeof a.okCallback==`function`&&a.okCallback(a.paint),a.style.display=`none`},u=function(){typeof a.cancelCallback==`function`&&a.cancelCallback(),a.style.display=`none`};Object.assign(a,{paint:new Er.Paint({copy:o.paint}),okCallback:typeof n==`function`?n:null,cancelCallback:typeof r==`function`?r:null});let d=null,f=window;a.paint.type===`none`&&(a.paint=new Er.Paint({solidColor:`ffffff`})),a.classList.add(`jGraduate_Picker`),a.innerHTML=`<ul class="jGraduate_tabs">
      <li class="jGraduate_tab_color jGraduate_tab_current" id="jGraduate_tab_color" data-type="col">${i.t(`config.jgraduate_solid_color`)}</li>
      <li class="jGraduate_tab_lingrad" id="jGraduate_tab_lingrad" data-type="lg">${i.t(`config.jgraduate_linear_gradient`)}</li>
      <li class="jGraduate_tab_radgrad" id="jGraduate_tab_radgrad" data-type="rg">${i.t(`config.jgraduate_radial_gradient`)}</li>
    </ul>
    <div class="jGraduate_colPick" id="jGraduate_colPick"></div>
    <div class="jGraduate_gradPick" id="jGraduate_gradPick"></div>
    <div class="jGraduate_LightBox" id="jGraduate_LightBox"></div>
    <div id="${s}_jGraduate_stopPicker" class="jGraduate_stopPicker"></div>`;let p=a.querySelector(`#jGraduate_colPick`),m=a.querySelector(`#jGraduate_gradPick`),h=`<div id="${s}_jGraduate_Swatch" class="jGraduate_Swatch">
        <h2 class="jGraduate_Title">${o.window.pickerTitle}</h2>
        <div id="${s}_jGraduate_GradContainer" class="jGraduate_GradContainer"></div>
        <div id="${s}_jGraduate_StopSlider" class="jGraduate_StopSlider"></div>
      </div>
      <div class="jGraduate_Form jGraduate_Points jGraduate_lg_field">
        <div class="jGraduate_StopSection">
          <label class="jGraduate_Form_Heading">${i.t(`config.jgraduate_begin_point`)}</label>
          <div class="jGraduate_Form_Section">
            <label>x:</label>
              <input type="text" id="${s}_jGraduate_x1" size="3" title="${i.t(`config.jgraduate_enter_starting_x`)}"/>
            <label>y:</label>
            <input type="text" id="${s}_jGraduate_y1" size="3" title="${i.t(`config.jgraduate_enter_starting_y`)}"/>
          </div>
        </div>
        <div class="jGraduate_StopSection">
          <label class="jGraduate_Form_Heading">${i.t(`config.jgraduate_end_point`)}</label>
          <div class="jGraduate_Form_Section">
            <label>x:</label>
            <input type="text" id="${s}_jGraduate_x2" size="3" title="${i.t(`config.jgraduate_enter_ending_x`)}"/>
            <label>y:</label>
            <input type="text" id="${s}_jGraduate_y2" size="3" title="${i.t(`config.jgraduate_enter_ending_y`)}"/>
          </div>
        </div>
      </div>
      <div class="jGraduate_Form jGraduate_Points jGraduate_rg_field">
        <div class="jGraduate_StopSection">
          <label class="jGraduate_Form_Heading">${i.t(`config.jgraduate_center_point`)}</label>
          <div class="jGraduate_Form_Section">
            <label>x:</label>
            <input type="text" id="${s}_jGraduate_cx" size="3" title="${i.t(`config.jgraduate_enter_value_x`)}"/>
            <label>y:</label>
            <input type="text" id="${s}_jGraduate_cy" size="3" title="${i.t(`config.jgraduate_enter_value_y`)}"/>
          </div>
        </div>
        <div class="jGraduate_StopSection">
          <label class="jGraduate_Form_Heading">${i.t(`config.jgraduate_focal_point`)}</label>
          <div class="jGraduate_Form_Section">
            <label>${i.t(`config.jgraduate_match_center`)} <input type="checkbox" checked="checked" id="${s}_jGraduate_match_ctr"/></label><br/>
            <label>x:</label>
            <input type="text" id="${s}_jGraduate_fx" size="3" title="${i.t(`config.jgraduate_enter_focal_x`)}"/>
            <label>y:</label>
            <input type="text" id="${s}_jGraduate_fy" size="3" title="${i.t(`config.jgraduate_enter_focal_y`)}"/>
          </div>
        </div>
      </div>
      <div class="jGraduate_StopSection jGraduate_SpreadMethod">
        <label class="jGraduate_Form_Heading">${i.t(`config.jgraduate_spread_method`)}</label>
        <div class="jGraduate_Form_Section">
          <select class="jGraduate_spreadMethod" id="jGraduate_spreadMethod">
            <option value=pad selected>${i.t(`properties.jgraduate_pad`)}</option>
            <option value=reflect>${i.t(`properties.jgraduate_reflect`)}</option>
            <option value=repeat>${i.t(`properties.jgraduate_repeat`)}</option>
          </select>
        </div>
      </div>
      <div class="jGraduate_Form">
        <div class="jGraduate_Slider jGraduate_RadiusField jGraduate_rg_field">
          <label class="prelabel">${i.t(`config.jgraduate_radius`)}</label>
          <div id="${s}_jGraduate_Radius" class="jGraduate_SliderBar jGraduate_Radius" title="${i.t(`config.jgraduate_set_radius`)}">
            <img id="${s}_jGraduate_RadiusArrows" class="jGraduate_RadiusArrows" src="${o.images.clientPath}rangearrows2.gif">
          </div>
          <label><input type="text" id="${s}_jGraduate_RadiusInput" size="3" value="100"/>%</label>
        </div>
        <div class="jGraduate_Slider jGraduate_EllipField jGraduate_rg_field">
          <label class="prelabel">${i.t(`config.jgraduate_ellip`)}</label>
          <div id="${s}_jGraduate_Ellip" class="jGraduate_SliderBar jGraduate_Ellip" title="${i.t(`config.jgraduate_set_ellip`)}">
            <img id="${s}_jGraduate_EllipArrows" class="jGraduate_EllipArrows" src="${o.images.clientPath}rangearrows2.gif">
          </div>
          <label><input type="text" id="${s}_jGraduate_EllipInput" size="3" value="0"/>%</label>
        </div>
        <div class="jGraduate_Slider jGraduate_AngleField jGraduate_rg_field">
          <label class="prelabel">${i.t(`config.jgraduate_angle`)}</label>
          <div id="${s}_jGraduate_Angle" class="jGraduate_SliderBar jGraduate_Angle" title="${i.t(`config.jgraduate_set_angle`)}">
            <img id="${s}_jGraduate_AngleArrows" class="jGraduate_AngleArrows" src="${o.images.clientPath}rangearrows2.gif">
          </div>
          <label><input type="text" id="${s}_jGraduate_AngleInput" size="3" value="0"/>${i.t(`config.jgraduate_deg`)}</label>
        </div>
        <div class="jGraduate_Slider jGraduate_OpacField">
          <label class="prelabel">${i.t(`config.jgraduate_opac`)}</label>
          <div id="${s}_jGraduate_Opac" class="jGraduate_SliderBar jGraduate_Opac" title="${i.t(`config.jgraduate_set_opac`)}">
            <img id="${s}_jGraduate_OpacArrows" class="jGraduate_OpacArrows" src="${o.images.clientPath}rangearrows2.gif">
          </div>
          <label><input type="text" id="${s}_jGraduate_OpacInput" size="3" value="100"/>%</label>
        </div>
      </div>
      <div class="jGraduate_OkCancel">
        <input type="button" id="${s}_jGraduate_Ok" class="jGraduate_Ok" value="${i.t(`common.ok`)}"/>
        <input type="button" id="${s}_jGraduate_Cancel" class="jGraduate_Cancel" value="${i.t(`common.cancel`)}"/>
      </div>`,g=document.createElement(`div`);for(g.innerHTML=h;g.children.length>0;)m.appendChild(g.children[0]);let _={},v=a.querySelectorAll(`.jGraduate_SliderBar`);for(let e of v)e.style.width=`145px`;let y=a.querySelector(`#`+s+`_jGraduate_GradContainer`),b=Ar(`svg`,{id:s+`_jgraduate_svg`,width:256,height:256,xmlns:Tr.svg},y),x=a.paint.type,S=a.paint[x],C=S,w=a.paint.alpha,T=x===`solidColor`;switch(x){case`solidColor`:case`linearGradient`:if(T||(C.id=s+`_lg_jgraduate_grad`,S=C=b.appendChild(C)),Ar(`radialGradient`,{id:s+`_rg_jgraduate_grad`},b),x===`linearGradient`)break;case`radialGradient`:T||(C.id=s+`_rg_jgraduate_grad`,S=C=b.appendChild(C)),Ar(`linearGradient`,{id:s+`_lg_jgraduate_grad`},b)}let E;if(T){S=C=a.querySelector(`#`+s+`_lg_jgraduate_grad`),d=a.paint[x],M(0,`#`+d,1);let e=typeof o.newstop;if(e===`string`)switch(o.newstop){case`same`:M(1,`#`+d,1);break;case`inverse`:{let e=``;for(let t=0;t<6;t+=2){let n=(255-Number.parseInt(d.substr(t,2),16)).toString(16);n.length<2&&(n=0+n),e+=n}M(1,`#`+e,1);break}case`white`:M(1,`#ffffff`,1);break;case`black`:M(1,`#000000`,1)}else if(e===`object`){let e=`opac`in o.newstop?o.newstop.opac:1;M(1,o.newstop.color||`#`+d,e)}}let D=Number.parseFloat(S.getAttribute(`x1`)||0),O=Number.parseFloat(S.getAttribute(`y1`)||0),ee=Number.parseFloat(S.getAttribute(`x2`)||1),te=Number.parseFloat(S.getAttribute(`y2`)||0),ne=Number.parseFloat(S.getAttribute(`cx`)||.5),re=Number.parseFloat(S.getAttribute(`cy`)||.5),ie=Number.parseFloat(S.getAttribute(`fx`)||ne),k=Number.parseFloat(S.getAttribute(`fy`)||re),ae=Ar(`rect`,{id:s+`_jgraduate_rect`,x:0,y:0,width:256,height:256,fill:`url(#`+s+`_jgraduate_grad)`,"fill-opacity":w/100},b),oe=document.createElement(`div`);oe.setAttribute(`class`,`grad_coord jGraduate_lg_field`),oe.setAttribute(`title`,`Begin Stop`),oe.textContent=1,oe.style.top=O*256,oe.style.left=D*256,oe.dataset.coord=`start`,y.appendChild(oe);let se=document.createElement(`div`);se.setAttribute(`class`,`grad_coord jGraduate_lg_field`),se.setAttribute(`title`,`End stop`),se.textContent=2,se.style.top=te*256,se.style.left=ee*256,se.dataset.coord=`end`,y.appendChild(se);let ce=document.createElement(`div`);ce.setAttribute(`class`,`grad_coord jGraduate_rg_field`),ce.setAttribute(`title`,`Center stop`),ce.textContent=`C`,ce.style.top=re*256,ce.style.left=ne*256,ce.dataset.coord=`center`,y.appendChild(ce);let A=document.createElement(`div`);A.setAttribute(`class`,`grad_coord jGraduate_rg_field`),A.setAttribute(`title`,`Focus point`),A.textContent=`F`,A.style.top=k*256,A.style.left=ie*256,A.style.display=`none`,A.dataset.coord=`focus`,A.setAttribute(`id`,s+`_jGraduate_focusCoord`),y.appendChild(A);let j,le=(e,t,n)=>{isNaN(Number.parseFloat(e.target.value))||e.target.value<0?e.target.value=0:e.target.value>1&&(e.target.value=1),(t[0]!==`f`||j)&&(n&&x===`radialGradient`||!n&&x===`linearGradient`)&&C.setAttribute(t,e.target.value);let r=n?t[0]===`c`?ce:A:t[1]===`1`?oe:se;t.includes(`x`)===`left`?r.style.left=e.target.value*256:t.includes(`x`)===`top`&&(r.style.top=e.target.value*256)};for(let[,e]of[`x1`,`y1`,`x2`,`y2`,`cx`,`cy`,`fx`,`fy`].entries()){let t=isNaN(e[1]),n=C.getAttribute(e);n||=t?`0.5`:e===`x2`?`1.0`:`0.0`,_[e]=a.querySelector(`#`+s+`_jGraduate_`+e),_[e].value=n,_[e].addEventListener(`change`,n=>le(n,e,t)),_[e].dispatchEvent(new Event(`change`))}function M(e,t,n,r,c){let l=c||Ar(`stop`,{id:`jq_stop_`+Math.floor(Math.random()*1e4+1),"stop-color":t,"stop-opacity":n,offset:e},C);c?(t=c.getAttribute(`stop-color`),n=c.getAttribute(`stop-opacity`),e=c.getAttribute(`offset`)):C.appendChild(l),n===null&&(n=1);let u=`M-6.2,0.9c3.6-4,6.7-4.3,6.7-12.4c-0.2,7.9,3.1,8.8,6.5,12.4c3.5,3.8,2.9,9.6,0,12.3c-3.1,2.8-10.4,2.7-13.2,0C-9.6,9.9-9.4,4.4-6.2,0.9z`,d=Ar(`path`,{id:`jq_pathbg_`+Math.floor(Math.random()*1e4+1),d:u,fill:`url(#jGraduate_trans)`,transform:`translate(`+(10+e*256)+`, 26)`},E),p=Ar(`path`,{d:u,fill:t,"fill-opacity":n,transform:`translate(`+(10+e*256)+`, 26)`,stroke:`#000`,"stroke-width":1.5},E);p.addEventListener(`mousedown`,function(e){return L(this),F=P,f.addEventListener(`mousemove`,G),f.addEventListener(`mouseup`,R),fe=hr(de),e.preventDefault(),!1}),p.dataset.stop=l.getAttribute(`id`),p.dataset.bg=d.getAttribute(`id`),p.addEventListener(`dblclick`,function(){a.querySelector(`#jGraduate_LightBox`).style.display=`block`;let e=this,n=Number(l.getAttribute(`stop-opacity`))||1,r=l.getAttribute(`stop-color`)||1,c=(Number.parseFloat(n)*255).toString(16);for(;c.length<2;)c=`0`+c;t=r.substr(1)+c;let u=a.querySelector(`#`+s+`_jGraduate_stopPicker`);u.style.left=`100px`,u.style.bottom=`15px`,Cr(u,{window:{title:`Pick the start color and opacity for the gradient`},images:{clientPath:o.images.clientPath},color:{active:t,alphaSupport:!0}},function(t){r=t.val(`hex`)?`#`+t.val(`hex`):`none`,n=t.val(`a`)===null?1:t.val(`a`)/256,e.setAttribute(`fill`,r),e.setAttribute(`fill-opacity`,n),l.setAttribute(`stop-color`,r),l.setAttribute(`stop-opacity`,n),a.querySelector(`#jGraduate_LightBox`).style.display=`none`,a.querySelector(`#`+s+`_jGraduate_stopPicker`).style.display=`none`},null,function(){a.querySelector(`#jGraduate_LightBox`).style.display=`none`,a.querySelector(`#`+s+`_jGraduate_stopPicker`).style.display=`none`},i)});let m=C.querySelectorAll(`stop`);for(let n of m){let r=n;if(Number(n.getAttribute(`offset`))>e){if(!t){let e=n.getAttribute(`stop-color`),t=n.getAttribute(`stop-opacity`);l.setAttribute(`stop-color`,e),p.setAttribute(`fill`,e),l.setAttribute(`stop-opacity`,t===null?1:t),p.setAttribute(`fill-opacity`,t===null?1:t)}r.insertAdjacentElement(`beforebegin`,l)}}return r&&L(p),l}function ue(){I.setAttribute(`display`,`none`);let e=P;delete e.dataset.stop,delete e.dataset.bg,P.parentNode.removeChild(P)}let de=a.querySelector(`#`+s+`_jGraduate_StopSlider`),N,P,F,I=Ar(`path`,{d:`m9.75,-6l-19.5,19.5m0,-19.5l19.5,19.5`,fill:`none`,stroke:`#D00`,"stroke-width":5,display:`none`},void 0);function L(e){P&&P.setAttribute(`stroke`,`#000`),e.setAttribute(`stroke`,`blue`),P=e}let fe;function R(){f.removeEventListener(`mousemove`,G),I.getAttribute(`display`)!==`none`&&ue(),F=null}let z=1,B=1,V=0,H=ne,U=re;function W(){let e=V?`rotate(`+V+`,`+H+`,`+U+`) `:``;if(z===1&&B===1)C.removeAttribute(`gradientTransform`);else{let t=-H*(z-1),n=-U*(B-1);C.setAttribute(`gradientTransform`,e+`translate(`+t+`,`+n+`) scale(`+z+`,`+B+`)`)}}function G(e){let t=e.pageX-fe.left,n=e.pageY-fe.top;t=t<10?10:t>266?266:t;let r=`translate(`+t+`, 26)`;n<-60||n>130?(I.setAttribute(`display`,`block`),I.setAttribute(`transform`,r)):I.setAttribute(`display`,`none`),F.setAttribute(`transform`,r),a.querySelector(`#`+F.dataset.bg).setAttribute(`transform`,r);let i=a.querySelector(`#`+F.dataset.stop),o=(t-10)/256;i.setAttribute(`offset`,o);let s=0,c=C.querySelectorAll(`stop`);[].forEach.call(c,function(e){let t=e.getAttribute(`offset`),n=e;t<s&&(n.previousElementSibling.insertAdjacentElement(`beforebegin`,n),N=C.querySelectorAll(`stop`)),s=t})}let pe=Ar(`svg`,{width:`100%`,height:45},de),me=Ar(`image`,{width:16,height:16},Ar(`pattern`,{width:16,height:16,patternUnits:`userSpaceOnUse`,id:`jGraduate_trans`},pe)),he=o.images.clientPath+`map-opacity.png`;me.setAttribute(`href`,he),svgEditor.$click(pe,function(e){fe=hr(de);let{target:t}=e;if(t.tagName===`path`)return;let n=e.pageX-fe.left-8;n=n<10?10:n>266?266:n,M(n/256,0,0,!0),e.stopPropagation()}),pe.addEventListener(`mouseover`,function(){pe.append(I)}),E=Ar(`g`,{},pe),Ar(`line`,{x1:10,y1:15,x2:266,y2:15,"stroke-width":2,stroke:`#000`},pe);let ge=m.querySelector(`#jGraduate_spreadMethod`);ge.addEventListener(`change`,function(){C.setAttribute(`spreadMethod`,this.value)});let K=null,_e=function(e){let t=e.pageX-ye.left,n=e.pageY-ye.top;t=t<0?0:t>256?256:t,n=n<0?0:n>256?256:n,K.style.left=t+`px`,K.style.top=n+`px`;let r=t/256,i=n/256,a=K.dataset.coord,o=C;switch(a){case`start`:_.x1.value=r,_.y1.value=i,o.setAttribute(`x1`,r),o.setAttribute(`y1`,i);break;case`end`:_.x2.value=r,_.y2.value=i,o.setAttribute(`x2`,r),o.setAttribute(`y2`,i);break;case`center`:_.cx.value=r,_.cy.value=i,o.setAttribute(`cx`,r),o.setAttribute(`cy`,i),H=r,U=i,W();break;case`focus`:_.fx.value=r,_.fy.value=i,o.setAttribute(`fx`,r),o.setAttribute(`fy`,i),W()}e.preventDefault()},ve=function(){K=null,f.removeEventListener(`mousemove`,_e),f.removeEventListener(`mouseup`,ve)};N=C.getElementsByTagNameNS(Tr.svg,`stop`);let q=N.length;if(q<2){for(;q<2;)C.append(document.createElementNS(Tr.svg,`stop`)),++q;N=C.getElementsByTagNameNS(Tr.svg,`stop`)}for(let e=0;e<q;e++)M(0,0,0,0,N[e]);ge.setAttribute(`value`,C.getAttribute(`spreadMethod`)||`pad`);let ye;j=!1,ae.setAttribute(`fill-opacity`,w/100);let be=a.querySelectorAll(`#`+s+` div.grad_coord`),xe=e=>{e.preventDefault(),K=e.target,ye=hr(K.parentNode),f.addEventListener(`mousemove`,_e),f.addEventListener(`mouseup`,ve)};for(let e of be)e.addEventListener(`mousedown`,xe);svgEditor.$click(a.querySelector(`#`+s+`_jGraduate_Ok`),function(){a.paint.type=x,a.paint[x]=C.cloneNode(!0),a.paint.solidColor=null,l()}),svgEditor.$click(a.querySelector(`#`+s+`_jGraduate_Cancel`),u),x===`radialGradient`&&(j?A.style.display=`block`:(A.style.display=`none`,_.fx.value=``,_.fy.value=``)),a.querySelector(`#`+s+`_jGraduate_match_ctr`).checked=!j;let Se,Ce;if(a.querySelector(`#`+s+`_jGraduate_match_ctr`).addEventListener(`change`,e=>{j=!e.target.checked,j?A.style.display=`block`:A.style.display=`none`,_.fx.value=``,_.fy.value=``;let t=C;if(!j)Se=t.getAttribute(`fx`),Ce=t.getAttribute(`fy`),t.removeAttribute(`fx`),t.removeAttribute(`fy`);else{let e=Se||.5,n=Ce||.5;t.setAttribute(`fx`,e),t.setAttribute(`fy`,n),_.fx.value=e,_.fy.value=n}}),N=C.getElementsByTagNameNS(Tr.svg,`stop`),q=N.length,q<2){for(;q<2;)C.append(document.createElementNS(Tr.svg,`stop`)),++q;N=C.getElementsByTagNameNS(Tr.svg,`stop`)}let we,Te=function(e){let{offset:{left:t}}=we,n=we.parent,r=e.pageX-t-Number.parseInt(getComputedStyle(n,null).getPropertyValue(`border-left-width`));r>145&&(r=145),r<=0&&(r=0);let i=r-5;switch(r/=145,we.type){case`radius`:r=(r*2)**2.5,r>.98&&r<1.02&&(r=1),r<=.01&&(r=.01),C.setAttribute(`r`,r);break;case`opacity`:a.paint.alpha=Number.parseInt(r*100),ae.setAttribute(`fill-opacity`,r);break;case`ellip`:z=1,B=1,r<.5?(r/=.5,z=r<=0?.01:r):r>.5&&(r/=.5,r=2-r,B=r<=0?.01:r),W(),--r,B===r+1&&(r=Math.abs(r));break;case`angle`:r-=.5,V=r*=180,W(),r/=100}we.elem.style.marginLeft=i+`px`,r=Math.round(r*100),we.input.value=r},Ee=0,De=0;if(x===`radialGradient`){let e=C.gradientTransform.baseVal;if(e.numberOfItems===2){let t=e.getItem(0),n=e.getItem(1);if(t.type===2&&n.type===3){let e=n.matrix;e.a===1?e.d!==1&&(Ee=Math.round((1-e.d)*100)):Ee=Math.round(-(1-e.a)*100)}}else if(e.numberOfItems===3){let t=e.getItem(0),n=e.getItem(1),r=e.getItem(2);if(t.type===4&&n.type===2&&r.type===3){De=Math.round(t.angle);let e=r.matrix;e.a===1?e.d!==1&&(Ee=Math.round((1-e.d)*100)):Ee=Math.round(-(1-e.a)*100)}}}let Oe={radius:{handle:`#`+s+`_jGraduate_RadiusArrows`,input:`#`+s+`_jGraduate_RadiusInput`,val:(C.getAttribute(`r`)||.5)*100},opacity:{handle:`#`+s+`_jGraduate_OpacArrows`,input:`#`+s+`_jGraduate_OpacInput`,val:a.paint.alpha||100},ellip:{handle:`#`+s+`_jGraduate_EllipArrows`,input:`#`+s+`_jGraduate_EllipInput`,val:Ee},angle:{handle:`#`+s+`_jGraduate_AngleArrows`,input:`#`+s+`_jGraduate_AngleInput`,val:De}};for(let[,[e,t]]of Object.entries(Object.entries(Oe))){let n=a.querySelector(t.handle),r=a.querySelector(t.input);n.addEventListener(`mousedown`,function(t){let i=n.parentNode;we={type:e,elem:n,input:r,parent:i,offset:hr(i)},f.addEventListener(`mousemove`,ke),f.addEventListener(`mouseup`,Ae),t.preventDefault()}),r.value=t.val,r.addEventListener(`change`,function(){let t=x===`radialGradient`,r=Number(this.value),i=0;switch(e){case`radius`:t&&C.setAttribute(`r`,r/100),i=(r/100)**(1/2.5)/2*145;break;case`opacity`:a.paint.alpha=r,ae.setAttribute(`fill-opacity`,r/100),i=145/100*r;break;case`ellip`:if(z=B=1,r===0){i=72.5;break}r>99.5&&(r=99.5),r>0?B=1-r/100:z=-(r/100)-1,i=145*((r+100)/2)/100,t&&W();break;case`angle`:V=r,i=V/180,i+=.5,i*=145,t&&W()}i>145?i=145:i<0&&(i=0),n.style.marginLeft=i-5+`px`}),r.dispatchEvent(new Event(`change`))}let ke=function(e){Te(e),e.preventDefault()},Ae=function(){f.removeEventListener(`mousemove`,ke),f.removeEventListener(`mouseup`,Ae),we=null},je=(a.paint.alpha*255/100).toString(16);for(;je.length<2;)je=`0`+je;je=je.split(`.`)[0],d=a.paint.solidColor===`none`?``:a.paint.solidColor+je,T||(d=N[0].getAttribute(`stop-color`)),Object.assign(wr.window,{alphaSupport:!0,effects:{type:`show`,speed:0}}),Cr(p,{window:{title:o.window.pickerTitle},images:{clientPath:o.images.clientPath},color:{active:d,alphaSupport:!0}},function(e){a.paint.type=`solidColor`,a.paint.alpha=e.val(`ahex`)?Math.round(e.val(`a`)/255*100):100,a.paint.solidColor=e.val(`hex`)?e.val(`hex`):`none`,a.paint.radialGradient=null,l()},null,function(){u()},i);let J=a.querySelectorAll(`.jGraduate_tabs li`),Me=e=>{for(let e of J)e.classList.remove(`jGraduate_tab_current`);e.target.classList.add(`jGraduate_tab_current`);let t=a.querySelectorAll(c+` > div`);[].forEach.call(t,function(e){e.style.display=`none`});let n=e.target.dataset.type;if(m.style.display=`block`,n===`rg`||n===`lg`){let e=a.querySelectorAll(`.jGraduate_`+n+`_field`);[].forEach.call(e,function(e){e.style.display=`block`});let t=a.querySelectorAll(`.jGraduate_`+(n===`lg`?`rg`:`lg`)+`_field`);[].forEach.call(t,function(e){e.style.display=`none`}),a.querySelectorAll(`#`+s+`_jgraduate_rect`)[0].setAttribute(`fill`,`url(#`+s+`_`+n+`_jgraduate_grad)`),x=n===`lg`?`linearGradient`:`radialGradient`;let r=a.querySelector(`#`+s+`_jGraduate_OpacInput`);r.value=a.paint.alpha,r.dispatchEvent(new Event(`change`));let i=a.querySelectorAll(`#`+s+`_`+n+`_jgraduate_grad`)[0];if(C!==i){let e=C.querySelectorAll(`stop`);for(;i.firstChild;)i.removeChild(i.firstChild);[].forEach.call(e,function(e){i.appendChild(e)}),C=i;let t=ge.getAttribute(`value`);C.setAttribute(`spreadMethod`,t)}j=n===`rg`&&C.getAttribute(`fx`)!==null&&(ne!==ie||re!==k);let o=a.querySelectorAll(`#`+s+`_jGraduate_focusCoord`);o[0].style.display===`none`?o[0].style.display=`block`:o[0].style.display=`none`,j&&(a.querySelectorAll(`#`+s+`_jGraduate_match_ctr`)[0].checked=!1)}else m.style.display=`none`,p.style.display=`block`};for(let e of J)svgEditor.$click(e,Me);let Ne=a.querySelectorAll(c+` > div`);[].forEach.call(Ne,function(e){e.style.display=`none`});for(let e of J)e.classList.remove(`jGraduate_tab_current`);let Pe;switch(a.paint.type){case`linearGradient`:Pe=a.querySelector(c+` .jGraduate_tab_lingrad`);break;case`radialGradient`:Pe=a.querySelector(c+` .jGraduate_tab_radgrad`);break;default:Pe=a.querySelector(c+` .jGraduate_tab_color`)}a.style.display=`block`,setTimeout(()=>{Pe.classList.add(`jGraduate_tab_current`),Pe.dispatchEvent(new Event(`click`))},10)}var Mr=class e{constructor(t,n){let r=new DOMParser().parseFromString(`<svg xmlns="http://www.w3.org/2000/svg" width="14" height="14">
          <rect
            fill="#000000" opacity="1" width="14" height="14"/>
          <defs><linearGradient id="gradbox_${e.ctr++}"/></defs>
        </svg>`,`text/xml`).documentElement;r=document.importNode(r,!0),t.appendChild(r),this.rect=r.firstElementChild,this.defs=r.getElementsByTagName(`defs`)[0],this.grad=this.defs.firstElementChild,this.type=n}setPaint(e){this.paint=e;let t=e.type,n=e.alpha/100,r=`none`;switch(t){case`solidColor`:r=e[t]===`none`?e[t]:`#`+e[t];break;case`linearGradient`:case`radialGradient`:this.grad.remove(),this.grad=e[t],this.defs.appendChild(this.grad),r=`url(#`+(this.grad.id=`gradbox_`+this.type)+`)`}this.rect.setAttribute(`fill`,r),this.rect.setAttribute(`opacity`,n)}static getPaint(e,t,n,r){let i={alpha:n};if(t.startsWith(`url(#`)){let n=e.getRefElem(t);n=n?n.cloneNode(!0):document.querySelectorAll(`#`+r+`_color defs *`)[0],n?i[n.tagName]=n:(console.error(`the color ${t} is referenced by an url that can't be identified - using 'none'`),i.solidColor=`none`)}else t.startsWith(`#`)&&(i.solidColor=t.substr(1));return new Er.Paint(i)}update(t,n){if(!n)return null;let{type:r}=this;switch(n.tagName){case`use`:case`image`:case`foreignObject`:return null;case`g`:case`a`:{let e=n.getElementsByTagName(`*`),t=null;for(let n=0,i=e.length;n<i;n++){let i=e[n].getAttribute(r);if(n===0)t=i;else if(t!==i){t=null;break}}if(t===null)return this._paintColor=null,null;this._paintColor=t,this._paintOpacity=1;break}default:{this._paintOpacity=Number.parseFloat(n.getAttribute(r+`-opacity`)),Number.isNaN(this._paintOpacity)&&(this._paintOpacity=1);let e=r===`fill`?`black`:`none`;this._paintColor=n.getAttribute(r)||e}}this._paintOpacity*=100;let i=e.getPaint(t,this._paintColor,this._paintOpacity,r);return this.setPaint(i),i}};Mr.ctr=0;var Nr=document.createElement(`template`);Nr.innerHTML=`
  <style>
  .jPicker .Icon {
    display: inline-block;
    height: 24px;
    position: relative;
    text-align: left;
    width: 25px
}

.jPicker .Icon span.Color, .jPicker .Icon span.Alpha {
    background-position: 2px 2px;
    display: block;
    height: 100%;
    left: 0;
    position: absolute;
    top: 0;
    width: 100%
}

.jPicker .Icon span.Image {
    background-repeat: no-repeat;
    cursor: pointer;
    display: block;
    height: 100%;
    left: 0;
    position: absolute;
    top: 0;
    width: 100%
}

.jPicker.Container {
    z-index: 10
}

table.jPicker {
    background-color: #efefef;
    border: 1px outset #666;
    font-family: Arial, Helvetica, Sans-Serif;
    font-size: 12px!important;
    margin: 0;
    padding: 5px;
    width: 545px;
    z-index: 20
}

.jPicker .Move {
    background-color: #ddd;
    border-color: #fff #666 #666 #fff;
    border-style: solid;
    border-width: 1px;
    cursor: move;
    height: 12px;
    padding: 0
}

.jPicker .Title {
    font-size: 11px!important;
    font-weight: bold;
    margin: -2px 0 0 0;
    padding: 0;
    text-align: center;
    width: 100%
}

.jPicker div.Map {
    border-bottom: 2px solid #fff;
    border-left: 2px solid #9a9a9a;
    border-right: 2px solid #fff;
    border-top: 2px solid #9a9a9a;
    cursor: crosshair;
    height: 260px;
    margin: 0 5px 0 5px;
    overflow: hidden;
    padding: 0;
    position: relative;
    width: 260px
}

.jPicker div[class="Map"] {
    height: 256px;
    width: 256px
}

.jPicker div.Bar {
    border-bottom: 2px solid #fff;
    border-left: 2px solid #9a9a9a;
    border-right: 2px solid #fff;
    border-top: 2px solid #9a9a9a;
    cursor: n-resize;
    height: 260px;
    margin: 12px 10px 0 5px;
    overflow: hidden;
    padding: 0;
    position: relative;
    width: 24px
}

.jPicker div[class="Bar"] {
    height: 256px;
    width: 20px
}

.jPicker .Map .Map1, .jPicker .Map .Map2, .jPicker .Map .Map3, .jPicker .Bar .Map1, .jPicker .Bar .Map2, .jPicker .Bar .Map3, .jPicker .Bar .Map4, .jPicker .Bar .Map5, .jPicker .Bar .Map6 {
    background-color: transparent;
    background-image: none;
    display: block;
    left: 0;
    position: absolute;
    top: 0
}

.jPicker .Map .Map1, .jPicker .Map .Map2, .jPicker .Map .Map3 {
    height: 2596px;
    width: 256px
}

.jPicker .Bar .Map1, .jPicker .Bar .Map2, .jPicker .Bar .Map3, .jPicker .Bar .Map4 {
    height: 3896px;
    width: 20px
}

.jPicker .Bar .Map5, .jPicker .Bar .Map6 {
    height: 256px;
    width: 20px
}

.jPicker .Map .Map1, .jPicker .Map .Map2, .jPicker .Bar .Map6 {
    background-repeat: no-repeat
}

.jPicker .Map .Map3, .jPicker .Bar .Map5 {
    background-repeat: repeat
}

.jPicker .Bar .Map1, .jPicker .Bar .Map2, .jPicker .Bar .Map3, .jPicker .Bar .Map4 {
    background-repeat: repeat-x
}

.jPicker .Map .Arrow {
    display: block;
    position: absolute
}

.jPicker .Bar .Arrow {
    display: block;
    left: 0;
    position: absolute
}

.jPicker .Preview {
    font-size: 9px;
    text-align: center
}

.jPicker .Preview div {
    border: 2px inset #eee;
    height: 62px;
    margin: 0 auto;
    padding: 0;
    width: 62px
}

.jPicker .Preview div span {
    border: 1px solid #000;
    display: block;
    height: 30px;
    margin: 0 auto;
    padding: 0;
    width: 60px
}

.jPicker .Preview .Active {
    border-bottom-width: 0
}

.jPicker .Preview .Current {
    border-top-width: 0;
    cursor: pointer
}

.jPicker .Button {
    text-align: center;
    width: 115px
}

.jPicker .Button input {
    width: 100px
}

.jPicker .Button .Ok {
    margin: 12px 0 5px 0
}

.jPicker td.Radio {
    margin: 0;
    padding: 0;
    width: 31px
}

.jPicker td.Radio input {
    margin: 0 5px 0 0;
    padding: 0
}

.jPicker td.Text {
    font-size: 12px!important;
    height: 22px;
    margin: 0;
    padding: 0;
    text-align: left;
    width: 70px
}

.jPicker tr.Hex td.Text {
    width: 100px
}

.jPicker td.Text input {
    background-color: #fff;
    border: 1px inset #aaa;
    height: 19px;
    margin: 0 0 0 5px;
    text-align: left;
    width: 30px
}

.jPicker td[class="Text"] input {
    height: 15px
}

.jPicker tr.Hex td.Text input.Hex {
    width: 50px
}

.jPicker tr.Hex td.Text input.AHex {
    width: 20px
}

.jPicker .Grid {
    text-align: center;
    width: 114px
}

.jPicker .Grid span.QuickColor {
    border: 1px inset #aaa;
    cursor: pointer;
    display: inline-block;
    height: 15px;
    line-height: 15px;
    margin: 0;
    padding: 0;
    width: 19px
}

.jPicker .Grid span[class="QuickColor"] {
    width: 17px
}
  /*
 * jGraduate Default CSS
 *
 * Copyright (c) 2010 Jeff Schiller
 * http://blog.codedread.com/
 *
 * Copyright (c) 2010 Alexis Deveria
 * http://a.deveria.com/
 *
 * Licensed under the MIT License
 */

h2.jGraduate_Title {
  font-family: Arial, Helvetica, Sans-Serif;
  font-size: 11px !important;
  font-weight: bold;
  margin: -13px 0px 0px 0px;
  padding: 0px;
  text-align: center;
}

.jGraduate_Picker {
  font-family: Arial, Helvetica, Sans-Serif;
  font-size: 12px;
  border-style: solid;
  border-color: lightgrey black black lightgrey;
  border-width: 1px;
  background-color: #EFEFEF;
  position: absolute;
  padding: 10px;
}

.jGraduate_tabs li {
  background-color: #ccc;
  display: inline;
  border: solid 1px grey;
  padding: 3px;
  margin: 2px;
  cursor: pointer;
}

li.jGraduate_tab_current {
  background-color: #EFEFEF;
  display: inline;
  padding: 3px;
  margin: 2px;
  border: solid 1px black;
  cursor: pointer;
}

.jGraduate_colPick {
  display: none;
}

.jGraduate_gradPick {
  display: none;
  border: outset 1px #666;
  padding: 10px 7px 5px 5px;
  overflow: auto;
}

.jGraduate_gradPick {
  display: none;
  border: outset 1px #666;
  padding: 10px 7px 5px 5px;
  overflow: auto;
/*  position: relative;*/
}

.jGraduate_tabs {
  position: relative;
  background-color: #EFEFEF;
  padding: 0px;
  margin: 0px;
  margin-bottom: 5px;
}

div.jGraduate_Swatch {
  float: left;
  margin: 8px;
}
div.jGraduate_GradContainer {
  border: 2px inset #EEE;
  background-image: url(./components/jgraduate/images/map-opacity.png);
  background-position: 0px 0px;
  height: 256px;
  width: 256px;
  position: relative;
}

div.jGraduate_GradContainer div.grad_coord {
  background: #000;
  border: 1px solid #fff;
  border-radius: 5px;
  -moz-border-radius: 5px;
  width: 10px;
  height: 10px;
  position: absolute;
  margin: -5px -5px;
  top: 0;
  left: 0;
  text-align: center;
  font-size: xx-small;
  line-height: 10px;
  color: #fff;
  text-decoration: none;
  cursor: pointer;
  -moz-user-select: none;
  -webkit-user-select: none;
}

.jGraduate_AlphaArrows {
  position: absolute;
  margin-top: -10px;
  margin-left: 250.5px;
}

div.jGraduate_Opacity {
  border: 2px inset #eee;
  margin-top: 14px;
  background-color: black;
  background-image: url(../images/Maps.png);
  background-position: 0px -2816px;
  height: 20px;
  cursor: ew-resize;
}

div.jGraduate_StopSlider {
/*  border: 2px inset #eee;*/
  margin: 0 0 0 -10px;
  width: 276px;
  overflow: visible;
  background: #efefef;
  height: 45px;
  cursor: pointer;
}

div.jGraduate_StopSection {
  width: 120px;
  text-align: center;
}

input.jGraduate_Ok, input.jGraduate_Cancel {
  display: block;
  width: 100px;
  margin-left: -4px;
  margin-right: -4px;
}
input.jGraduate_Ok {
  margin: 9px -4px 5px -4px;
}

.colorBox {
  float: left;
  height: 16px;
  width: 16px;
  border: 1px solid var(--border-color);
  cursor: pointer;
  margin: 4px 4px 4px 30px;
}

.colorBox + label {
  float: left;
  margin-top: 7px;
}

label.jGraduate_Form_Heading {
  position: relative;
  top: 10px;
  background-color: #EFEFEF;
  padding: 2px;
  font-weight: bold;
  font-size: 13px;
}

div.jGraduate_Form_Section {
  border-style: solid;
  border-width: 1px;
  border-color: grey;
  -moz-border-radius: 5px;
  -webkit-border-radius: 5px;
  padding: 15px 5px 5px 5px;
  margin: 5px 2px;
  width: 110px;
  text-align: center;
  overflow: auto;
}

div.jGraduate_Form_Section label {
  padding: 0 2px;
}

div.jGraduate_StopSection input[type=text],
div.jGraduate_Slider input[type=text] {
  width: 33px;
}

div.jGraduate_LightBox {
  position: fixed;
  top: 0px;
  left: 0px;
  right: 0px;
  bottom: 0px;
  background-color: #000;
  opacity: 0.5;
  display: none;
}

div.jGraduate_stopPicker {
  position: absolute;
  display: none;
  background: #E8E8E8;
}


.jGraduate_gradPick {
  width: 535px;
}

.jGraduate_gradPick div.jGraduate_OpacField {

  position: absolute;
  left: 0;
  bottom: 5px;
/*
  width: 270px;

  left: 284px;
  width: 266px;
  height: 200px;
  top: 167px;
  margin: -3px 3px 0px 4px;
*/
}

.jGraduate_gradPick .jGraduate_Form {
  float: left;
  width: 270px;
  position: absolute;
  left: 284px;
  width: 266px;
  height: 200px;
  top: 167px;
  margin: -3px 3px 0px 10px;
}

.jGraduate_gradPick .jGraduate_Points {
  position: static;
  width: 150px;
  margin-left: 0;
}

.jGraduate_SpreadMethod {
  position: absolute;
  right: 8px;
  top: 100px;
}

.jGraduate_Colorblocks {
  display: table;
  border-spacing: 0 5px;
}

.jGraduate_colorblock {
  display: table-row;
}

.jGraduate_Colorblocks .jGraduate_colorblock > * {
  display: table-cell;
  vertical-align: middle;
  margin: 0;
  float: none;
}

.jGraduate_gradPick div.jGraduate_StopSection {
  float: left;
  width: 133px;
  margin-top: -8px;
}


.jGraduate_gradPick .jGraduate_Form_Section {
  padding-top: 9px;
}


.jGraduate_Slider {
  text-align: center;
  float: left;
  width: 100%;
}

.jGraduate_Slider .jGraduate_Form_Section {
  border: none;
  width: 250px;
  padding: 0 2px;
  overflow: visible;
}

.jGraduate_Slider label {
  display: inline-block;
  float: left;
  line-height: 50px;
  padding: 0;
}

.jGraduate_Slider label.prelabel {
  width: 40px;
  text-align: left;
}

.jGraduate_SliderBar {
  width: 140px;
  float: left;
  margin-right: 5px;
  border:1px solid #BBB;
  height:20px;
  margin-top:14px;
  margin-left:5px;
  position: relative;
}

div.jGraduate_Slider input {
  margin-top: 5px;
}

div.jGraduate_Slider img {
  top: 0;
  left: 0;
  position: absolute;
  margin-top: -10px;
  cursor:ew-resize;
}


.jGraduate_gradPick .jGraduate_OkCancel {
  position: absolute;
  top: 39px;
  right: 10px;
  width: 113px;

}

.jGraduate_OpacField {
  position: absolute;
  right: -10px;
  bottom: 0;
}
  #logo {
    height: 18px;
    width: 18px;
  }
  #block {
    height: 17px;
    width: 14px;
    float: right;
    background-color: darkgrey;
  }
  #picker {
    background: var(--input-color);
    height: 23px;
    line-height: 23px;
    border-radius: 3px;
    width: 52px;
    display: flex;
    align-items: center;
    margin-right: 4px;
    margin-top: 1px;
    justify-content: space-evenly;
  }
  #color_picker {
    z-index: 1000;
    bottom: 0;
  }
  </style>
  <div id="picker">
      <img src="logo.svg" alt="icon" id="logo">
      <label for="color" title="" id="label"></label>
      <div id="block">
      </div>
  </div>
  <!-- hidden div -->
  <div id="color_picker"></div>
`;var Pr=class extends HTMLElement{constructor(){super(),this._shadowRoot=this.attachShadow({mode:`open`}),this._shadowRoot.append(Nr.content.cloneNode(!0)),this.$logo=this._shadowRoot.getElementById(`logo`),this.$label=this._shadowRoot.getElementById(`label`),this.$block=this._shadowRoot.getElementById(`block`),this.paintBox=null,this.i18next=null,this.$picker=this._shadowRoot.getElementById(`picker`),this.$color_picker=this._shadowRoot.getElementById(`color_picker`),this.imgPath=svgEditor.configObj.curConfig.imgPath}init(e){this.i18next=e,this.setAttribute(`config-change_xxx_color`,X(`config.change_xxx_color`))}static get observedAttributes(){return[`label`,`src`,`type`,`config-change_xxx_color`]}attributeChangedCallback(e,t,n){if(t!==n)switch(e){case`src`:this.$logo.setAttribute(`src`,this.imgPath+`/`+n);break;case`label`:this.setAttribute(`title`,X(n));break;case`type`:this.$label.setAttribute(`title`,`config.pick_paint_opavity`);break;case`config-change_xxx_color`:this.$label.setAttribute(`title`,n);break;default:console.error(`unknown attribute: ${e}`)}}get label(){return this.$label.getAttribute(`title`)}set label(e){this.setAttribute(`label`,e)}get type(){return this.getAttribute(`type`)}set type(e){this.setAttribute(`type`,e)}get src(){return this.getAttribute(`src`)}set src(e){this.setAttribute(`src`,e)}jGraduateMethodAsync(){return new Promise((e,t)=>{jr(this.$color_picker,{images:{clientPath:`./components/jgraduate/images/`},paint:this.paintBox.paint,window:{pickerTitle:this.label},newstop:`inverse`},t=>e(t),()=>t(Error(`jGraduate cancelled`)),this.i18next)})}async setJGraduateMethod(){try{let e=await this.jGraduateMethodAsync(),t=new Er.Paint(e);this.setPaint(t),this.dispatchEvent(new CustomEvent(`change`,{detail:{paint:t}}))}catch{}finally{this.$color_picker.style.display=`none`}}update(e,t,n){let r=this.paintBox.update(e,t);if(this.$color_picker.style.display===`block`&&this.setJGraduateMethod(),r&&n){this.setPaint(r);let e=new CustomEvent(`change`,{detail:{paint:r}});this.dispatchEvent(e)}}setPaint(e){this.paintBox.setPaint(e)}connectedCallback(){this.paintBox=new Mr(this.$block,this.type),svgEditor.$click(this.$picker,()=>{this.setJGraduateMethod()})}};customElements.define(`se-colorpicker`,Pr);var Fr=document.createElement(`template`);Fr.innerHTML=`
<style>
select {
  margin-top: 8px;
  background-color: var(--input-color);
  appearance: none;
  outline: none;
  padding: 3px;
}
label {
  margin-left: 2px;
}
::slotted(*) {
  padding:0;
  width:100%;
}
</style>
  <label></label>
  <select>
  </select>

`;var Ir=class extends HTMLElement{constructor(){super(),this._shadowRoot=this.attachShadow({mode:`open`}),this._shadowRoot.append(Fr.content.cloneNode(!0)),this.$select=this._shadowRoot.querySelector(`select`),this.$label=this._shadowRoot.querySelector(`label`)}static get observedAttributes(){return[`label`,`width`,`height`,`options`,`values`,`title`,`disabled`]}attributeChangedCallback(e,t,n){let r;if(t!==n)switch(e){case`label`:this.$label.textContent=X(n);break;case`title`:this.$select.setAttribute(`title`,X(n));break;case`disabled`:n===null?this.$select.removeAttribute(`disabled`):this.$select.setAttribute(`disabled`,n);break;case`height`:this.$select.style.height=n;break;case`width`:this.$select.style.width=n;break;case`options`:if(n===``)for(;this.$select.firstChild;)this.$select.removeChild(this.$select.firstChild);else r=n.split(`,`),r.forEach(e=>{let t=document.createElement(`OPTION`),n=document.createTextNode(X(e));t.appendChild(n),this.$select.appendChild(t)});break;case`values`:if(n===``)for(;this.$select.firstChild;)this.$select.removeChild(this.$select.firstChild);else r=n.split(`::`),r.forEach((e,t)=>{this.$select.children[t].setAttribute(`value`,e)});break;default:console.error(`unknown attribute: ${e}`)}}get label(){return this.getAttribute(`label`)}set label(e){this.setAttribute(`label`,e)}get width(){return this.getAttribute(`width`)}set width(e){this.setAttribute(`width`,e)}get height(){return this.getAttribute(`height`)}set height(e){this.setAttribute(`height`,e)}get value(){return this.$select.value}set value(e){this.$select.value=e}get disabled(){return this.$select.getAttribute(`disabled`)}set disabled(e){this.$select.setAttribute(`disabled`,e)}connectedCallback(){let e=this;this.$select.addEventListener(`change`,()=>{let t=this.$select.value,n=new CustomEvent(`change`,{detail:{value:t}});e.dispatchEvent(n),e.value=t})}};customElements.define(`se-select`,Ir);var Lr=document.createElement(`template`);Lr.innerHTML=`
  <style>
  #layersLabel {
    font-size: 13px;
    line-height: normal;
    font-weight: 700;
  }
  </style>
  <div></div>
`;var Rr=class extends HTMLElement{constructor(){super(),this._shadowRoot=this.attachShadow({mode:`open`}),this._shadowRoot.append(Lr.content.cloneNode(!0)),this.$div=this._shadowRoot.querySelector(`div`)}static get observedAttributes(){return[`text`,`value`,`style`,`title`,`id`]}attributeChangedCallback(e,t,n){if(t!==n)switch(e){case`text`:this.$div.textContent=X(n);break;case`title`:this.$div.setAttribute(`title`,X(n));break;case`style`:this.$div.style=n;break;case`id`:this.$div.id=n;break;case`value`:this.$div.value=n;break;default:console.error(`unknown attribute: ${e}`)}}get text(){return this.$div.textContent}set text(e){this.$div.setAttribute(`title`,X(e))}get value(){return this.value}set value(e){this.value=e}get title(){return this.getAttribute(`title`)}set title(e){this.setAttribute(`title`,e)}connectedCallback(){}};customElements.define(`se-text`,Rr);export{it as i,vr as n,_r as r,Er as t};