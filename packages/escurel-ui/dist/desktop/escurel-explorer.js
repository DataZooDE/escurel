var go=Object.defineProperty;var fo=Object.getOwnPropertyDescriptor;var g=(n,r,e,t)=>{for(var i=t>1?void 0:t?fo(r,e):r,s=n.length-1,a;s>=0;s--)(a=n[s])&&(i=(t?a(r,e,i):a(i))||i);return t&&i&&go(r,e,i),i};var zn=["list_skills","list_instances","search","resolve","expand","neighbours","update_page","delete_page","ingest_upload","provenance_ancestry"],mo=["fetch_blob","validate","capture_event","list_events","list_inbox","assign_event","dismiss_event","query_instance","list_drafts","diff_draft","promote_draft","discard_draft"],vo=[...zn,...mo],bo=new Set(zn),xo=new Set(vo);function Vt(n,r){return r==="personal"?n.filter(e=>bo.has(e.name)):r==="knowledge"?n.filter(e=>xo.has(e.name)):[...n]}var Wt=globalThis,jt=Wt.ShadowRoot&&(Wt.ShadyCSS===void 0||Wt.ShadyCSS.nativeShadow)&&"adoptedStyleSheets"in Document.prototype&&"replace"in CSSStyleSheet.prototype,Pr=Symbol(),On=new WeakMap,vt=class{constructor(r,e,t){if(this._$cssResult$=!0,t!==Pr)throw Error("CSSResult is not constructable. Use `unsafeCSS` or `css` instead.");this.cssText=r,this.t=e}get styleSheet(){let r=this.o,e=this.t;if(jt&&r===void 0){let t=e!==void 0&&e.length===1;t&&(r=On.get(e)),r===void 0&&((this.o=r=new CSSStyleSheet).replaceSync(this.cssText),t&&On.set(e,r))}return r}toString(){return this.cssText}},Nn=n=>new vt(typeof n=="string"?n:n+"",void 0,Pr),M=(n,...r)=>{let e=n.length===1?n[0]:r.reduce((t,i,s)=>t+(a=>{if(a._$cssResult$===!0)return a.cssText;if(typeof a=="number")return a;throw Error("Value passed to 'css' function must be a 'css' function result: "+a+". Use 'unsafeCSS' to pass non-literal values, but take care to ensure page security.")})(i)+n[s+1],n[0]);return new vt(e,n,Pr)},Hn=(n,r)=>{if(jt)n.adoptedStyleSheets=r.map(e=>e instanceof CSSStyleSheet?e:e.styleSheet);else for(let e of r){let t=document.createElement("style"),i=Wt.litNonce;i!==void 0&&t.setAttribute("nonce",i),t.textContent=e.cssText,n.appendChild(t)}},Mr=jt?n=>n:n=>n instanceof CSSStyleSheet?(r=>{let e="";for(let t of r.cssRules)e+=t.cssText;return Nn(e)})(n):n;var{is:yo,defineProperty:ko,getOwnPropertyDescriptor:wo,getOwnPropertyNames:$o,getOwnPropertySymbols:_o,getPrototypeOf:So}=Object,Ut=globalThis,qn=Ut.trustedTypes,Ro=qn?qn.emptyScript:"",To=Ut.reactiveElementPolyfillSupport,bt=(n,r)=>n,xt={toAttribute(n,r){switch(r){case Boolean:n=n?Ro:null;break;case Object:case Array:n=n==null?n:JSON.stringify(n)}return n},fromAttribute(n,r){let e=n;switch(r){case Boolean:e=n!==null;break;case Number:e=n===null?null:Number(n);break;case Object:case Array:try{e=JSON.parse(n)}catch{e=null}}return e}},Gt=(n,r)=>!yo(n,r),Vn={attribute:!0,type:String,converter:xt,reflect:!1,useDefault:!1,hasChanged:Gt};Symbol.metadata??=Symbol("metadata"),Ut.litPropertyMetadata??=new WeakMap;var Re=class extends HTMLElement{static addInitializer(r){this._$Ei(),(this.l??=[]).push(r)}static get observedAttributes(){return this.finalize(),this._$Eh&&[...this._$Eh.keys()]}static createProperty(r,e=Vn){if(e.state&&(e.attribute=!1),this._$Ei(),this.prototype.hasOwnProperty(r)&&((e=Object.create(e)).wrapped=!0),this.elementProperties.set(r,e),!e.noAccessor){let t=Symbol(),i=this.getPropertyDescriptor(r,t,e);i!==void 0&&ko(this.prototype,r,i)}}static getPropertyDescriptor(r,e,t){let{get:i,set:s}=wo(this.prototype,r)??{get(){return this[e]},set(a){this[e]=a}};return{get:i,set(a){let d=i?.call(this);s?.call(this,a),this.requestUpdate(r,d,t)},configurable:!0,enumerable:!0}}static getPropertyOptions(r){return this.elementProperties.get(r)??Vn}static _$Ei(){if(this.hasOwnProperty(bt("elementProperties")))return;let r=So(this);r.finalize(),r.l!==void 0&&(this.l=[...r.l]),this.elementProperties=new Map(r.elementProperties)}static finalize(){if(this.hasOwnProperty(bt("finalized")))return;if(this.finalized=!0,this._$Ei(),this.hasOwnProperty(bt("properties"))){let e=this.properties,t=[...$o(e),..._o(e)];for(let i of t)this.createProperty(i,e[i])}let r=this[Symbol.metadata];if(r!==null){let e=litPropertyMetadata.get(r);if(e!==void 0)for(let[t,i]of e)this.elementProperties.set(t,i)}this._$Eh=new Map;for(let[e,t]of this.elementProperties){let i=this._$Eu(e,t);i!==void 0&&this._$Eh.set(i,e)}this.elementStyles=this.finalizeStyles(this.styles)}static finalizeStyles(r){let e=[];if(Array.isArray(r)){let t=new Set(r.flat(1/0).reverse());for(let i of t)e.unshift(Mr(i))}else r!==void 0&&e.push(Mr(r));return e}static _$Eu(r,e){let t=e.attribute;return t===!1?void 0:typeof t=="string"?t:typeof r=="string"?r.toLowerCase():void 0}constructor(){super(),this._$Ep=void 0,this.isUpdatePending=!1,this.hasUpdated=!1,this._$Em=null,this._$Ev()}_$Ev(){this._$ES=new Promise(r=>this.enableUpdating=r),this._$AL=new Map,this._$E_(),this.requestUpdate(),this.constructor.l?.forEach(r=>r(this))}addController(r){(this._$EO??=new Set).add(r),this.renderRoot!==void 0&&this.isConnected&&r.hostConnected?.()}removeController(r){this._$EO?.delete(r)}_$E_(){let r=new Map,e=this.constructor.elementProperties;for(let t of e.keys())this.hasOwnProperty(t)&&(r.set(t,this[t]),delete this[t]);r.size>0&&(this._$Ep=r)}createRenderRoot(){let r=this.shadowRoot??this.attachShadow(this.constructor.shadowRootOptions);return Hn(r,this.constructor.elementStyles),r}connectedCallback(){this.renderRoot??=this.createRenderRoot(),this.enableUpdating(!0),this._$EO?.forEach(r=>r.hostConnected?.())}enableUpdating(r){}disconnectedCallback(){this._$EO?.forEach(r=>r.hostDisconnected?.())}attributeChangedCallback(r,e,t){this._$AK(r,t)}_$ET(r,e){let t=this.constructor.elementProperties.get(r),i=this.constructor._$Eu(r,t);if(i!==void 0&&t.reflect===!0){let s=(t.converter?.toAttribute!==void 0?t.converter:xt).toAttribute(e,t.type);this._$Em=r,s==null?this.removeAttribute(i):this.setAttribute(i,s),this._$Em=null}}_$AK(r,e){let t=this.constructor,i=t._$Eh.get(r);if(i!==void 0&&this._$Em!==i){let s=t.getPropertyOptions(i),a=typeof s.converter=="function"?{fromAttribute:s.converter}:s.converter?.fromAttribute!==void 0?s.converter:xt;this._$Em=i;let d=a.fromAttribute(e,s.type);this[i]=d??this._$Ej?.get(i)??d,this._$Em=null}}requestUpdate(r,e,t,i=!1,s){if(r!==void 0){let a=this.constructor;if(i===!1&&(s=this[r]),t??=a.getPropertyOptions(r),!((t.hasChanged??Gt)(s,e)||t.useDefault&&t.reflect&&s===this._$Ej?.get(r)&&!this.hasAttribute(a._$Eu(r,t))))return;this.C(r,e,t)}this.isUpdatePending===!1&&(this._$ES=this._$EP())}C(r,e,{useDefault:t,reflect:i,wrapped:s},a){t&&!(this._$Ej??=new Map).has(r)&&(this._$Ej.set(r,a??e??this[r]),s!==!0||a!==void 0)||(this._$AL.has(r)||(this.hasUpdated||t||(e=void 0),this._$AL.set(r,e)),i===!0&&this._$Em!==r&&(this._$Eq??=new Set).add(r))}async _$EP(){this.isUpdatePending=!0;try{await this._$ES}catch(e){Promise.reject(e)}let r=this.scheduleUpdate();return r!=null&&await r,!this.isUpdatePending}scheduleUpdate(){return this.performUpdate()}performUpdate(){if(!this.isUpdatePending)return;if(!this.hasUpdated){if(this.renderRoot??=this.createRenderRoot(),this._$Ep){for(let[i,s]of this._$Ep)this[i]=s;this._$Ep=void 0}let t=this.constructor.elementProperties;if(t.size>0)for(let[i,s]of t){let{wrapped:a}=s,d=this[i];a!==!0||this._$AL.has(i)||d===void 0||this.C(i,void 0,s,d)}}let r=!1,e=this._$AL;try{r=this.shouldUpdate(e),r?(this.willUpdate(e),this._$EO?.forEach(t=>t.hostUpdate?.()),this.update(e)):this._$EM()}catch(t){throw r=!1,this._$EM(),t}r&&this._$AE(e)}willUpdate(r){}_$AE(r){this._$EO?.forEach(e=>e.hostUpdated?.()),this.hasUpdated||(this.hasUpdated=!0,this.firstUpdated(r)),this.updated(r)}_$EM(){this._$AL=new Map,this.isUpdatePending=!1}get updateComplete(){return this.getUpdateComplete()}getUpdateComplete(){return this._$ES}shouldUpdate(r){return!0}update(r){this._$Eq&&=this._$Eq.forEach(e=>this._$ET(e,this[e])),this._$EM()}updated(r){}firstUpdated(r){}};Re.elementStyles=[],Re.shadowRootOptions={mode:"open"},Re[bt("elementProperties")]=new Map,Re[bt("finalized")]=new Map,To?.({ReactiveElement:Re}),(Ut.reactiveElementVersions??=[]).push("2.1.2");var Nr=globalThis,Wn=n=>n,Kt=Nr.trustedTypes,jn=Kt?Kt.createPolicy("lit-html",{createHTML:n=>n}):void 0,Jn="$lit$",Me=`lit$${Math.random().toFixed(9).slice(2)}$`,Xn="?"+Me,Io=`<${Xn}>`,Ge=document,kt=()=>Ge.createComment(""),wt=n=>n===null||typeof n!="object"&&typeof n!="function",Hr=Array.isArray,Eo=n=>Hr(n)||typeof n?.[Symbol.iterator]=="function",Fr=`[ 	
\f\r]`,yt=/<(?:(!--|\/[^a-zA-Z])|(\/?[a-zA-Z][^>\s]*)|(\/?$))/g,Un=/-->/g,Gn=/>/g,je=RegExp(`>|${Fr}(?:([^\\s"'>=/]+)(${Fr}*=${Fr}*(?:[^ 	
\f\r"'\`<>=]|("|')|))|$)`,"g"),Kn=/'/g,Qn=/"/g,Zn=/^(?:script|style|textarea|title)$/i,qr=n=>(r,...e)=>({_$litType$:n,strings:r,values:e}),o=qr(1),Y=qr(2),Vl=qr(3),we=Symbol.for("lit-noChange"),c=Symbol.for("lit-nothing"),Yn=new WeakMap,Ue=Ge.createTreeWalker(Ge,129);function ei(n,r){if(!Hr(n)||!n.hasOwnProperty("raw"))throw Error("invalid template strings array");return jn!==void 0?jn.createHTML(r):r}var Co=(n,r)=>{let e=n.length-1,t=[],i,s=r===2?"<svg>":r===3?"<math>":"",a=yt;for(let d=0;d<e;d++){let l=n[d],p,h,u=-1,v=0;for(;v<l.length&&(a.lastIndex=v,h=a.exec(l),h!==null);)v=a.lastIndex,a===yt?h[1]==="!--"?a=Un:h[1]!==void 0?a=Gn:h[2]!==void 0?(Zn.test(h[2])&&(i=RegExp("</"+h[2],"g")),a=je):h[3]!==void 0&&(a=je):a===je?h[0]===">"?(a=i??yt,u=-1):h[1]===void 0?u=-2:(u=a.lastIndex-h[2].length,p=h[1],a=h[3]===void 0?je:h[3]==='"'?Qn:Kn):a===Qn||a===Kn?a=je:a===Un||a===Gn?a=yt:(a=je,i=void 0);let f=a===je&&n[d+1].startsWith("/>")?" ":"";s+=a===yt?l+Io:u>=0?(t.push(p),l.slice(0,u)+Jn+l.slice(u)+Me+f):l+Me+(u===-2?d:f)}return[ei(n,s+(n[e]||"<?>")+(r===2?"</svg>":r===3?"</math>":"")),t]},$t=class n{constructor({strings:r,_$litType$:e},t){let i;this.parts=[];let s=0,a=0,d=r.length-1,l=this.parts,[p,h]=Co(r,e);if(this.el=n.createElement(p,t),Ue.currentNode=this.el.content,e===2||e===3){let u=this.el.content.firstChild;u.replaceWith(...u.childNodes)}for(;(i=Ue.nextNode())!==null&&l.length<d;){if(i.nodeType===1){if(i.hasAttributes())for(let u of i.getAttributeNames())if(u.endsWith(Jn)){let v=h[a++],f=i.getAttribute(u).split(Me),x=/([.?@])?(.*)/.exec(v);l.push({type:1,index:s,name:x[2],strings:f,ctor:x[1]==="."?Lr:x[1]==="?"?Br:x[1]==="@"?zr:nt}),i.removeAttribute(u)}else u.startsWith(Me)&&(l.push({type:6,index:s}),i.removeAttribute(u));if(Zn.test(i.tagName)){let u=i.textContent.split(Me),v=u.length-1;if(v>0){i.textContent=Kt?Kt.emptyScript:"";for(let f=0;f<v;f++)i.append(u[f],kt()),Ue.nextNode(),l.push({type:2,index:++s});i.append(u[v],kt())}}}else if(i.nodeType===8)if(i.data===Xn)l.push({type:2,index:s});else{let u=-1;for(;(u=i.data.indexOf(Me,u+1))!==-1;)l.push({type:7,index:s}),u+=Me.length-1}s++}}static createElement(r,e){let t=Ge.createElement("template");return t.innerHTML=r,t}};function rt(n,r,e=n,t){if(r===we)return r;let i=t!==void 0?e._$Co?.[t]:e._$Cl,s=wt(r)?void 0:r._$litDirective$;return i?.constructor!==s&&(i?._$AO?.(!1),s===void 0?i=void 0:(i=new s(n),i._$AT(n,e,t)),t!==void 0?(e._$Co??=[])[t]=i:e._$Cl=i),i!==void 0&&(r=rt(n,i._$AS(n,r.values),i,t)),r}var Dr=class{constructor(r,e){this._$AV=[],this._$AN=void 0,this._$AD=r,this._$AM=e}get parentNode(){return this._$AM.parentNode}get _$AU(){return this._$AM._$AU}u(r){let{el:{content:e},parts:t}=this._$AD,i=(r?.creationScope??Ge).importNode(e,!0);Ue.currentNode=i;let s=Ue.nextNode(),a=0,d=0,l=t[0];for(;l!==void 0;){if(a===l.index){let p;l.type===2?p=new _t(s,s.nextSibling,this,r):l.type===1?p=new l.ctor(s,l.name,l.strings,this,r):l.type===6&&(p=new Or(s,this,r)),this._$AV.push(p),l=t[++d]}a!==l?.index&&(s=Ue.nextNode(),a++)}return Ue.currentNode=Ge,i}p(r){let e=0;for(let t of this._$AV)t!==void 0&&(t.strings!==void 0?(t._$AI(r,t,e),e+=t.strings.length-2):t._$AI(r[e])),e++}},_t=class n{get _$AU(){return this._$AM?._$AU??this._$Cv}constructor(r,e,t,i){this.type=2,this._$AH=c,this._$AN=void 0,this._$AA=r,this._$AB=e,this._$AM=t,this.options=i,this._$Cv=i?.isConnected??!0}get parentNode(){let r=this._$AA.parentNode,e=this._$AM;return e!==void 0&&r?.nodeType===11&&(r=e.parentNode),r}get startNode(){return this._$AA}get endNode(){return this._$AB}_$AI(r,e=this){r=rt(this,r,e),wt(r)?r===c||r==null||r===""?(this._$AH!==c&&this._$AR(),this._$AH=c):r!==this._$AH&&r!==we&&this._(r):r._$litType$!==void 0?this.$(r):r.nodeType!==void 0?this.T(r):Eo(r)?this.k(r):this._(r)}O(r){return this._$AA.parentNode.insertBefore(r,this._$AB)}T(r){this._$AH!==r&&(this._$AR(),this._$AH=this.O(r))}_(r){this._$AH!==c&&wt(this._$AH)?this._$AA.nextSibling.data=r:this.T(Ge.createTextNode(r)),this._$AH=r}$(r){let{values:e,_$litType$:t}=r,i=typeof t=="number"?this._$AC(r):(t.el===void 0&&(t.el=$t.createElement(ei(t.h,t.h[0]),this.options)),t);if(this._$AH?._$AD===i)this._$AH.p(e);else{let s=new Dr(i,this),a=s.u(this.options);s.p(e),this.T(a),this._$AH=s}}_$AC(r){let e=Yn.get(r.strings);return e===void 0&&Yn.set(r.strings,e=new $t(r)),e}k(r){Hr(this._$AH)||(this._$AH=[],this._$AR());let e=this._$AH,t,i=0;for(let s of r)i===e.length?e.push(t=new n(this.O(kt()),this.O(kt()),this,this.options)):t=e[i],t._$AI(s),i++;i<e.length&&(this._$AR(t&&t._$AB.nextSibling,i),e.length=i)}_$AR(r=this._$AA.nextSibling,e){for(this._$AP?.(!1,!0,e);r!==this._$AB;){let t=Wn(r).nextSibling;Wn(r).remove(),r=t}}setConnected(r){this._$AM===void 0&&(this._$Cv=r,this._$AP?.(r))}},nt=class{get tagName(){return this.element.tagName}get _$AU(){return this._$AM._$AU}constructor(r,e,t,i,s){this.type=1,this._$AH=c,this._$AN=void 0,this.element=r,this.name=e,this._$AM=i,this.options=s,t.length>2||t[0]!==""||t[1]!==""?(this._$AH=Array(t.length-1).fill(new String),this.strings=t):this._$AH=c}_$AI(r,e=this,t,i){let s=this.strings,a=!1;if(s===void 0)r=rt(this,r,e,0),a=!wt(r)||r!==this._$AH&&r!==we,a&&(this._$AH=r);else{let d=r,l,p;for(r=s[0],l=0;l<s.length-1;l++)p=rt(this,d[t+l],e,l),p===we&&(p=this._$AH[l]),a||=!wt(p)||p!==this._$AH[l],p===c?r=c:r!==c&&(r+=(p??"")+s[l+1]),this._$AH[l]=p}a&&!i&&this.j(r)}j(r){r===c?this.element.removeAttribute(this.name):this.element.setAttribute(this.name,r??"")}},Lr=class extends nt{constructor(){super(...arguments),this.type=3}j(r){this.element[this.name]=r===c?void 0:r}},Br=class extends nt{constructor(){super(...arguments),this.type=4}j(r){this.element.toggleAttribute(this.name,!!r&&r!==c)}},zr=class extends nt{constructor(r,e,t,i,s){super(r,e,t,i,s),this.type=5}_$AI(r,e=this){if((r=rt(this,r,e,0)??c)===we)return;let t=this._$AH,i=r===c&&t!==c||r.capture!==t.capture||r.once!==t.once||r.passive!==t.passive,s=r!==c&&(t===c||i);i&&this.element.removeEventListener(this.name,this,t),s&&this.element.addEventListener(this.name,this,r),this._$AH=r}handleEvent(r){typeof this._$AH=="function"?this._$AH.call(this.options?.host??this.element,r):this._$AH.handleEvent(r)}},Or=class{constructor(r,e,t){this.element=r,this.type=6,this._$AN=void 0,this._$AM=e,this.options=t}get _$AU(){return this._$AM._$AU}_$AI(r){rt(this,r)}};var Ao=Nr.litHtmlPolyfillSupport;Ao?.($t,_t),(Nr.litHtmlVersions??=[]).push("3.3.3");var ti=(n,r,e)=>{let t=e?.renderBefore??r,i=t._$litPart$;if(i===void 0){let s=e?.renderBefore??null;t._$litPart$=i=new _t(r.insertBefore(kt(),s),s,void 0,e??{})}return i._$AI(n),i};var Vr=globalThis,P=class extends Re{constructor(){super(...arguments),this.renderOptions={host:this},this._$Do=void 0}createRenderRoot(){let r=super.createRenderRoot();return this.renderOptions.renderBefore??=r.firstChild,r}update(r){let e=this.render();this.hasUpdated||(this.renderOptions.isConnected=this.isConnected),super.update(r),this._$Do=ti(e,this.renderRoot,this.renderOptions)}connectedCallback(){super.connectedCallback(),this._$Do?.setConnected(!0)}disconnectedCallback(){super.disconnectedCallback(),this._$Do?.setConnected(!1)}render(){return we}};P._$litElement$=!0,P.finalized=!0,Vr.litElementHydrateSupport?.({LitElement:P});var Po=Vr.litElementPolyfillSupport;Po?.({LitElement:P});(Vr.litElementVersions??=[]).push("4.2.2");var B=M`
  :host {
    --escurel-skill: var(--vscode-charts-purple, #6D28D9);
    --escurel-instance: var(--vscode-charts-blue, #0B4F4A);
    --escurel-event: var(--vscode-charts-orange, #B45309);
    --escurel-run: var(--vscode-charts-green, #047857);
    --escurel-run-failed: var(--vscode-errorForeground, #B91C1C);
    /* One colour for every rule: in high contrast that is contrastBorder, otherwise rules alternated
       between it and the widget border. Outer leaf falls back to Nidorel Light border. */
    --escurel-border: var(
      --vscode-contrastBorder,
      var(--vscode-widget-border, var(--vscode-panel-border, #E2E8F0))
    );
    --escurel-muted: var(--vscode-descriptionForeground, #475569);
    color: var(--vscode-foreground, #0F172A);
    font-family: var(--vscode-font-family, system-ui, -apple-system, sans-serif);
    font-size: var(--vscode-font-size, 13px);
    background: var(--vscode-editor-background, #FFFFFF);
    display: block;
  }
  button {
    font: inherit;
    color: inherit;
    background: none;
    /* High-contrast themes paint buttons black on black and rely on this border to
       show where one is; VS Code sets both tokens only there, so light and dark
       stay borderless. A transparent border here made every button in every
       webview indistinguishable from text in high contrast. */
    border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
    border-radius: 2px;
    padding: 2px 8px;
    cursor: pointer;
  }
  button:focus-visible {
    outline: 1px solid var(--vscode-focusBorder, #0B4F4A);
    outline-offset: 1px;
  }
  /* The one thing to do on a page: the filled button of the VS Code theme (Nidorel teal outside VS Code). */
  button.primary {
    background: var(--vscode-button-background, #0B4F4A);
    color: var(--vscode-button-foreground, #FFFFFF);
  }
  button.primary:hover {
    background: var(--vscode-button-hoverBackground, #093E3A);
  }
  .chip {
    display: inline-block;
    padding: 0 6px;
    border-radius: 9px;
    font-size: 0.85em;
    line-height: 1.6;
    background: var(--vscode-badge-background, #F8FAFC);
    color: var(--vscode-badge-foreground, #0F172A);
    /* High contrast drops the fill; the outline keeps it a chip. Transparent elsewhere. */
    border: 1px solid var(--vscode-contrastBorder, transparent);
  }
  .muted {
    color: var(--escurel-muted);
  }
  @keyframes escurel-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @keyframes escurel-progress-slide {
    0% {
      transform: translateX(-100%);
    }
    100% {
      transform: translateX(320%);
    }
  }
  .escurel-spinner {
    display: inline-block;
    width: 12px;
    height: 12px;
    border: 1.75px solid currentColor;
    border-right-color: transparent;
    border-radius: 50%;
    vertical-align: -2px;
    margin-right: 6px;
    flex-shrink: 0;
    animation: escurel-spin 0.7s linear infinite;
  }
  .escurel-progress-bar {
    position: sticky;
    top: 0;
    left: 0;
    right: 0;
    z-index: 20;
    height: 2px;
    width: 100%;
    overflow: hidden;
    background: color-mix(in srgb, var(--vscode-button-background, #0B4F4A) 15%, transparent);
    pointer-events: none;
    flex-shrink: 0;
  }
  .escurel-progress-bar::after {
    content: '';
    display: block;
    height: 100%;
    width: 32%;
    border-radius: 999px;
    background: var(--vscode-button-background, #0B4F4A);
    animation: escurel-progress-slide 1.15s cubic-bezier(0.4, 0, 0.2, 1) infinite;
  }
  button.btn-busy {
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  /* For people who ask the system for less motion. */
  @media (prefers-reduced-motion: reduce) {
    *,
    *::before,
    *::after {
      animation: none !important;
      transition: none !important;
      scroll-behavior: auto !important;
    }
  }
  /* When the system forces colours, state must not rest on fills: keep every chip, badge and button
     outlined, in the system's own colours. */
  @media (forced-colors: active) {
    .chip,
    .badge,
    button {
      border: 1px solid ButtonText;
      forced-color-adjust: auto;
    }
  }
`,Qt=M`
  .split {
    position: relative;
    display: inline-flex;
    vertical-align: middle;
  }
  .split .primary,
  .split .chevron {
    border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
    padding: 2px 10px;
    color: var(--vscode-button-foreground, #FFFFFF);
  }
  .split .primary {
    border-radius: 2px 0 0 2px;
  }
  .split .chevron {
    border-radius: 0 2px 2px 0;
    padding: 2px 6px;
    border-left: 1px solid var(--vscode-editor-background, #FFFFFF);
  }
  .skill-button .primary,
  .skill-button .chevron {
    /* Dark and high-contrast themes define charts.purple as a LIGHT purple, which made the white
       label about 3:1. Mixing in black keeps the hue and the label above 4.5:1 in every theme. */
    background: color-mix(in srgb, var(--escurel-skill) 62%, black);
  }
  .instance-button .primary {
    background: var(--vscode-button-secondaryBackground, #F8FAFC);
    color: var(--escurel-instance);
    font-weight: 600;
  }
  .instance-button .chevron {
    background: var(--vscode-button-secondaryBackground, #F8FAFC);
    color: var(--escurel-skill);
  }
  .split [role='menu'] {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    z-index: 5;
    min-width: 240px;
    margin: 0;
    padding: 4px 0;
    list-style: none;
    background: var(--vscode-menu-background, var(--vscode-editorWidget-background, #FFFFFF));
    color: var(--vscode-menu-foreground, var(--vscode-foreground, #0F172A));
    border: 1px solid var(--vscode-menu-border, var(--escurel-border));
    box-shadow: 0 2px 8px var(--vscode-widget-shadow, rgba(15, 23, 42, 0.12));
  }
  .split [role='menu'].up {
    top: auto;
    bottom: calc(100% + 4px);
  }
  .split [role='menuitem'] {
    display: block;
    width: 100%;
    text-align: left;
    padding: 4px 12px;
    border: 0;
    border-radius: 0;
    color: inherit;
  }
  .split [role='menuitem']:hover,
  .split [role='menuitem']:focus-visible {
    background: var(--vscode-menu-selectionBackground, var(--vscode-list-hoverBackground, #F8FAFC));
    color: var(--vscode-menu-selectionForeground, inherit);
    outline: 1px solid var(--vscode-focusBorder, #0B4F4A);
    outline-offset: -1px;
  }
  .split .menu-header {
    padding: 2px 12px 6px;
    font-size: 0.85em;
    color: var(--escurel-muted);
  }
`,ri=M`
  escurel-field {
    display: contents;
  }
  .field {
    display: grid;
    grid-template-columns: minmax(120px, 180px) 1fr;
    gap: 4px 12px;
    align-items: center;
    padding: 4px 0;
    border-bottom: 1px solid var(--escurel-border);
  }
  .name {
    color: var(--escurel-muted);
  }
  .required {
    color: var(--vscode-editorWarning-foreground, #B45309);
  }
  .badge {
    border: 1px solid var(--escurel-border);
    border-radius: 9px;
    padding: 0 8px;
  }
  .links {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .markdown {
    white-space: pre-wrap;
    font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
  }
  input,
  textarea {
    font: inherit;
    color: var(--vscode-input-foreground, #0F172A);
    background: var(--vscode-input-background, #FFFFFF);
    border: 1px solid var(--vscode-input-border, var(--escurel-border));
    border-radius: 2px;
    padding: 2px 6px;
  }
  input:disabled,
  textarea:disabled {
    opacity: 0.8;
  }
`;var Mo=Object.freeze({"--vscode-font-family":'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif',"--vscode-font-size":"13px","--vscode-editor-font-family":"ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace","--vscode-editor-background":"#FFFFFF","--vscode-sideBar-background":"#F8FAFC","--vscode-editorWidget-background":"#F8FAFC","--vscode-menu-background":"#FFFFFF","--vscode-menu-foreground":"#0F172A","--vscode-menu-border":"#E2E8F0","--vscode-menu-selectionBackground":"#F1F5F9","--vscode-menu-selectionForeground":"#0F172A","--vscode-foreground":"#0F172A","--vscode-descriptionForeground":"#475569","--vscode-widget-border":"#E2E8F0","--vscode-panel-border":"#E2E8F0","--vscode-focusBorder":"#0B4F4A","--vscode-button-background":"#0B4F4A","--vscode-button-foreground":"#FFFFFF","--vscode-button-hoverBackground":"#093E3A","--vscode-button-secondaryBackground":"#F8FAFC","--vscode-button-secondaryForeground":"#0F172A","--vscode-button-secondaryHoverBackground":"#E2E8F0","--vscode-badge-background":"#F1F5F9","--vscode-badge-foreground":"#0F172A","--vscode-input-background":"#FFFFFF","--vscode-input-foreground":"#0F172A","--vscode-input-border":"#CBD5E1","--vscode-list-hoverBackground":"#F1F5F9","--vscode-editor-inactiveSelectionBackground":"#E2E8F0","--vscode-textLink-foreground":"#0B4F4A","--vscode-textLink-activeForeground":"#093E3A","--vscode-textBlockQuote-background":"#F8FAFC","--vscode-textCodeBlock-background":"#F8FAFC","--vscode-charts-purple":"#6D28D9","--vscode-charts-blue":"#0B4F4A","--vscode-charts-orange":"#B45309","--vscode-charts-green":"#047857","--vscode-errorForeground":"#B91C1C","--vscode-editorWarning-foreground":"#B45309","--vscode-editorInfo-foreground":"#0B4F4A","--vscode-widget-shadow":"rgba(15, 23, 42, 0.08)"}),ic=`:root {
${Object.entries(Mo).map(([n,r])=>`  ${n}: ${r};`).join(`
`)}
}`;var Ke=class extends Error{constructor(r,e){super(r),this.name="EscurelRpcError",this.code=e}};function ni(n){return n!==null&&typeof n=="object"?n:void 0}function Yt(n,r="The request failed."){if(n instanceof Ke)return n;if(typeof n=="string")return new Ke(n||r);let e=ni(n),t=[ni(e?.data)?.code,e?.code].find(s=>typeof s=="string"&&s!==""),i=typeof e?.message=="string"&&e.message?e.message:r;return new Ke(i,t)}function Z(n){return n instanceof Error?n.message:String(n)}function Fo(n){if(!(n.label_skill!=="escurel:run-control-result"||!n.body))try{let r=JSON.parse(n.body);if(!r||typeof r!="object")return;let e=r;if(typeof e.action!="string"||typeof e.outcome!="string")return;let t=n.provenance?.control;return{action:e.action,outcome:e.outcome,runId:typeof e.run_id=="string"?e.run_id:null,detail:typeof e.detail=="string"?e.detail:null,newRunId:typeof e.new_run_id=="string"?e.new_run_id:void 0,requestEventId:typeof t?.request_event_id=="string"?t.request_event_id:void 0}}catch{return}}function St(n){switch(n.outcome){case"cancelled":return"Run cancelled.";case"injected":return"Message sent. The agent reads it as its next turn.";case"unsupported":return`This agent${n.detail?` (${n.detail})`:""} cannot take a message while it runs.`;case"not_live":return`That run is not running any more${n.detail?` (${n.detail})`:""}.`;case"requeued":{let r=n.action==="retry"?"Retried":"Requeued";return n.newRunId?`${r}; a new run has started.`:`${r}.`}case"paused":return"Agents paused.";case"resumed":return"Agents resumed.";case"refused":return n.detail?`The runner refused: ${n.detail}.`:"The runner refused that request.";default:return n.outcome}}function Do(n,r){for(let e of n){let t=Fo(e);if(t?.action===r.action&&t.requestEventId===r.eventId&&(!r.runId||t.runId===r.runId))return t}}async function ii(n,r,e=5){let t;for(let i=0;i<e;i+=1){let{events:s,next_cursor:a,has_more:d}=await n(t),l=Do(s,r);if(l)return l;if(!d||!a)return;t=a}}async function si(n){let r=n.now()+n.timeoutMs,e=!1;for(;!n.cancelled()&&n.now()<r;){try{let t=await n.find();if(e=!1,t!==void 0)return{kind:"result",result:t}}catch{e=!0}if(n.cancelled())break;await n.sleep(n.intervalMs)}return n.cancelled()?{kind:"cancelled"}:{kind:"timeout",lookupFailed:e}}function Lo(n,r){return r&&(n===9||n===10)?!1:n<=31||n>=127&&n<=159||n>=8203&&n<=8207||n>=8234&&n<=8238||n>=8288&&n<=8292||n>=8294&&n<=8297||n===65279}function Wr(n,r){let e="";for(let t of n)Lo(t.codePointAt(0),r)||(e+=t);return e}function C(n,r=400){n.length>r*8&&(n=n.slice(0,r*8));let e=Wr(n.replace(/[\t\n\r]+/g," "),!1).replace(/\s+/g," ").trim(),t=[...e];return t.length<=r?e:`${t.slice(0,r-1).join("")}\u2026`}function oe(n,r=4e3){n.length>r*4&&(n=n.slice(0,r*4));let e=[...Wr(n.replace(/\r\n?/g,`
`),!0)];return e.length<=r?e.join(""):e.slice(0,r).join("")}function oi(n,r=400){return[...Wr(n.length>r*4?n.slice(0,r*4):n,!1)].slice(0,r).join("")}function Qe(n){return n.split("/").pop().replace(/\.md$/,"")}function W(n,r){let e=Qe(n);if(r)return C(e.startsWith(`${r}__`)?e.slice(r.length+2):e,160);let t=e.indexOf("__");return C(t>=0?e.slice(t+2):e,160)}function jr(n){let r=/(?:^|\/)instances\/(.+)$/.exec(n);if(!r)return;let e=r[1],t=e.indexOf("/");if(t>0)return e.slice(0,t);let i=e.replace(/\.md$/,""),s=i.indexOf("__");return s>0?i.slice(0,s):void 0}var Jt=["low","medium","high","max"],Bo=/^[A-Za-z0-9._:/@-]{1,128}$/,zo=new Set(["echo","muse","delegate"]),Oo={claude:["opus","sonnet","haiku"],"claude-code":["opus","sonnet","haiku"],codex:["gpt-5.4","gpt-5.3-codex","o3"],gemini:["gemini-3-pro-preview","gemini-2.5-pro","gemini-2.5-flash"],"gemini-vertex":["gemini-3-pro-preview","gemini-2.5-pro","gemini-2.5-flash"],agy:["opus","sonnet","gemini-2.5-pro"],"openai-compatible":["gpt-5","qwen3-coder-plus"],alibaba:["qwen3-coder-plus","qwen3-max"],hetzner:["gpt-5","qwen3-coder-plus"]};function No(n){let r="";for(let t of n){let i=t.toLowerCase();i>="a"&&i<="z"||i>="0"&&i<="9"?r+=i:r.endsWith("-")||(r+="-")}return r.replace(/^-+|-+$/g,"")||"runner"}function it(n,r){let e=r?.find(t=>t.startsWith("runner:")&&t.length>7);return e||`runner:${No(n).slice(0,57)}`}function Ho(n){let r=n.trim().toLowerCase();return r.startsWith("runner:")||r.startsWith("ledger:")||r.startsWith("escurel:")}function di(n){return(n??[]).map(r=>r.trim()).filter(r=>r.length>0&&!Ho(r))}function Tt(n){return n.display_name?.trim()||n.runner_id}function Kr(n){switch((n??"").toLowerCase()){case"low":return"Low";case"medium":return"Medium";case"high":return"High";case"max":return"Max";default:return"Default"}}function qo(n,r=Date.now()){let e=typeof n.age_s=="number"&&Number.isFinite(n.age_s)?n.age_s:void 0;if(e===void 0&&n.last_seen){let s=Date.parse(n.last_seen);Number.isNaN(s)||(e=Math.max(0,Math.floor((r-s)/1e3)))}if(e===void 0||e<0)return"";if(e<60)return`${Math.max(1,Math.floor(e))}s ago`;let t=Math.floor(e/60);if(t<60)return`${t}m ago`;let i=Math.floor(t/60);return i<24?`${i}h ago`:`${Math.floor(i/24)}d ago`}function Ur(n){let r=(n??"").trim().toLowerCase();if(!r)return["opus","sonnet","gpt-5.4","gemini-2.5-pro"];let e=Oo[r];return e?[...e]:[]}function Rt(n){return(n.harnesses??[]).filter(r=>r.available!==!1&&!!r.name?.trim())}function Xt(n){let r=Rt(n),e=n.default_harness?.trim();return e&&r.some(t=>t.name===e)?e:r[0]?.name??e??n.harnesses?.[0]?.name}function Zt(n,r){if(!(!n||!r))return(n.harnesses??[]).find(e=>e.name===r)}function li(n,r){return(n.labels??[]).includes(r)?!0:r.startsWith("runner:")?it(n.runner_id,n.labels)===r:!1}function ai(n,r){if(!n||n.invalid)return!1;if((n.labels??[]).map(i=>i.trim()).filter(Boolean).some(i=>li(r,i)))return!0;let t=n.harness?.trim();if(t){let i=Rt(r).map(a=>a.name),s=Xt(r);if(i.includes(t)&&s!==t)return!0}return!1}function Vo(n,r,e){let t=e.filter(i=>!li(n,i));if(t.length>0)return{compatible:!1,reason:`missing ${t.join(", ")}`};if(r){let i=(n.harnesses??[]).find(s=>s.name===r);if(!i)return{compatible:!1,reason:`no ${r}`};if(i.available===!1){let s=(i.probe_error??"").toLowerCase();return s.includes("login")||s.includes("auth")?{compatible:!1,reason:`${r} login required`}:{compatible:!1,reason:`${r} unavailable`}}}return{compatible:!0}}function Wo(n,r,e,t){let i=t?.trim();if(i&&!Bo.test(i))return{mode:"combobox",options:Ur(e),invalidReason:"Model names may only contain letters, digits, and . _ : / @ - (max 128 chars)"};let s=n??(r.length===1?r[0]:void 0),a=s?.allowed_models;if(Array.isArray(a)){if(a.length===0)return{mode:"locked",options:[],...i?{invalidReason:"Model overrides are locked by runner"}:{}};if(a.includes("*"))return{mode:"combobox",options:Ur(e)};let d=[...new Set(a.map(l=>l.trim()).filter(Boolean))];return{mode:"select",options:d,...i&&!d.includes(i)?{invalidReason:`Model "${i}" is not allowed on ${Tt(s)}`}:{}}}return!s&&r.length>0&&r.every(l=>Array.isArray(l.allowed_models)&&l.allowed_models.length===0)?{mode:"locked",options:[],...i?{invalidReason:"Model overrides are locked by runner"}:{}}:{mode:"combobox",options:Ur(e)}}function jo(n,r,e,t){let i=e?.trim(),s;if(n&&i){let a=Zt(n,i);Array.isArray(a?.thinking_levels)&&(s=a.thinking_levels.filter(d=>Jt.includes(d)))}else if(i&&r.length>0){let d=r.map(l=>Zt(l,i)).filter(l=>!!l).map(l=>l.thinking_levels).filter(l=>Array.isArray(l));if(d.length>0){let l=new Set;for(let p of d)for(let h of p)Jt.includes(h)&&l.add(h);s=Jt.filter(p=>l.has(p))}}if(s===void 0&&(i&&zo.has(i.toLowerCase())?s=[]:s=[...Jt]),s.length===0){let a=i?`${i} does not support thinking levels`:"Harness does not support thinking levels";return{supported:!1,levels:[],reason:a,...t?{invalidReason:a}:{}}}return t&&!s.includes(t)?{supported:!0,levels:s,invalidReason:`${i||"Harness"} does not support thinking "${t}"`}:{supported:!0,levels:s}}function Uo(n){let r=new Map;for(let e of n)for(let t of Rt(e))r.has(t.name)||r.set(t.name,t);return[...r.values()]}function Gr(n){return n.map(r=>r?.trim()).filter(Boolean).join(" \xB7 ")}function te(n,r,e,t=Date.now()){let i=r.runnerId?.trim()||void 0,s=r.harness?.trim()||void 0,a=r.model?.trim()||void 0,d=r.thinking||void 0,l=!!(i||s||a||d),p=n?.requires,h=!!p?.invalid,u=p?.harness?.trim()||void 0,v=(p?.labels??[]).map(S=>S.trim()).filter(Boolean),f=!!(u&&s&&u!==s),x=s??u,y=e.map(S=>{let V=S.status==="online",ae=Rt(S),ge=Xt(S),mt=Zt(S,ge)?.default_model?.trim()||void 0,et=S.default_thinking||void 0,tt=h?{compatible:!1,reason:"invalid skill requires"}:f?{compatible:!1,reason:`requires ${u}`}:Vo(S,x,v),We=V&&tt.compatible&&(!S.exclusive||ai(p,S)),qt=V?void 0:qo(S,t);return{runnerId:S.runner_id,displayName:Tt(S),runtime:S,online:V,compatible:tt.compatible,autoEligible:We,...tt.reason?{incompatibleReason:tt.reason}:{},...qt?{offlineAge:qt}:{},...ge?{defaultHarness:ge}:{},...mt?{defaultModel:mt}:{},...et?{defaultThinking:et}:{},availableHarnesses:ae}}),w=y.filter(S=>S.online),b=y.filter(S=>S.autoEligible),_=i?y.find(S=>S.runnerId===i):void 0,T,E=[],z=[];i?(T=_?.runtime,E=_&&_.online&&_.compatible?[_.runtime]:[],z=_?_.availableHarnesses:[]):(E=b.map(S=>S.runtime),E.length===1?(T=E[0],z=Rt(T)):z=Uo(E.length>0?E:w.map(S=>S.runtime)));let O=T?Xt(T):E.length>0?(()=>{let S=new Set(E.map(V=>Xt(V)).filter(Boolean));return S.size===1?[...S][0]:void 0})():void 0,X=s??n?.harness?.trim()??u??O,F=T&&Zt(T,X)?.default_model?.trim()||void 0,se=a??n?.model?.trim()??F,ve=T?.default_thinking||void 0,be=jo(T,E,X,d),xe=d??n?.thinking??(be.supported?ve:void 0),Ze=Wo(T,E,X,a),Ht=i?it(i,_?.runtime.labels):void 0,ue={eligibleRunners:E,...T?{resolvedRunner:T}:{},runners:y,harnessChoices:z,...X?{effectiveHarness:X}:{},...se?{effectiveModel:se}:{},...xe?{effectiveThinking:xe}:{},modelPolicy:Ze,thinkingPolicy:be,hasOverrides:l,...Ht?{pinnedRunnerLabel:Ht}:{}};if(h)return{...ue,status:"invalid",tone:"error",ctaMode:"disabled",summary:"Skill requires is invalid",detail:"Fix this skill\u2019s `requires:` declaration before running it.",canStartRunner:!1};if(f)return{...ue,status:"invalid",tone:"error",ctaMode:"disabled",summary:`Requires harness ${u}`,detail:`This skill requires harness "${u}" (conflicts with "${s}").`,canStartRunner:!1};if(_&&!_.compatible)return{...ue,status:"invalid",tone:"error",ctaMode:"disabled",summary:`${_.displayName} incompatible (${_.incompatibleReason})`,detail:`${_.displayName} cannot run this skill: ${_.incompatibleReason}.`,canStartRunner:!1};if(Ze.invalidReason)return{...ue,status:"invalid",tone:"error",ctaMode:"disabled",summary:Ze.invalidReason,detail:Ze.invalidReason,canStartRunner:!1};if(be.invalidReason)return{...ue,status:"invalid",tone:"error",ctaMode:"disabled",summary:be.invalidReason,detail:be.invalidReason,canStartRunner:!1};if(i){if(!_||!_.online){let S=_?.displayName??i,V=_?.offlineAge,ae=V?` (${V})`:"";return{...ue,status:"pinned_offline",tone:"warn",ctaMode:"queue",summary:`${S} (offline)${V?` \xB7 ${V}`:""}`,detail:`${S} is offline${ae}. Switch to Auto or queue for when it returns.`,canStartRunner:w.length===0,pinnedMissingOrOffline:{runnerId:i,displayName:S,...V?{offlineAge:V}:{}}}}return{...ue,status:"ready_pinned",tone:"ok",ctaMode:"run",summary:Gr([_.displayName,X,se,xe]),canStartRunner:!1}}if(w.length===0)return{...ue,status:"no_runner_online",tone:"offline",ctaMode:"queue",summary:"No runner online",detail:"Start the local runner to execute immediately, or queue for later.",canStartRunner:!0};if(b.length===1){let S=b[0],V=Gr([X,se,xe]);return{...ue,status:"ready_auto_single",tone:"ok",ctaMode:"run",summary:V?`Auto \u2192 ${S.displayName} \xB7 ${V}`:`Auto \u2192 ${S.displayName}`,canStartRunner:!1}}if(b.length>1){let S=Gr([X,se??(X?"default":void 0),xe]);return{...ue,status:"ready_auto_multi",tone:"ok",ctaMode:"run",summary:S?`Auto (${b.length} eligible) \xB7 ${S}`:`Auto (${b.length} eligible)`,canStartRunner:!1}}let Ve=y.find(S=>!S.online&&S.compatible&&(!S.runtime.exclusive||ai(p,S.runtime))),$=[...v.length?v:[],...x?[x]:[]],I=$.length?`Requires ${$.join(", ")}`:"",A=w.some(S=>S.compatible&&S.runtime.exclusive),L,j;if(Ve&&I){let S=Ve.offlineAge?` (${Ve.offlineAge})`:"";L=`${I} \u2014 ${Ve.displayName} offline${S}`,j=`${Ve.displayName} matches ${$.join(", ")} but is offline${S}.`}else I?(L=`${I} \u2014 no matching runner`,j=`No online runner satisfies ${$.join(", ")}.`):A?(L="Exclusive runners only \u2014 pick a runner",j="Online runners are in exclusive mode. Pin a runner explicitly or queue."):(L="No eligible runner online",j="No online runner can currently claim this skill.");return{...ue,status:"unroutable",tone:"warn",ctaMode:"queue",summary:L,detail:j,canStartRunner:!1}}var Qr=8192;function Go(n,r){let e=(r??"").trim().toLowerCase(),t=n?.harnesses?.find(i=>i.name.trim().toLowerCase()===e);return typeof t?.supports_inject=="boolean"?t.supports_inject:void 0}function ci(n){if(n.status!=="running")return;let r=n.harness?.trim();if(!r)return{available:!1,reason:"This run does not say which agent runs it, so it cannot be steered from here."};switch(Go(n.heldBy,r)){case!0:return{available:!0};case!1:return{available:!1,reason:`The ${r} agent cannot take a message while it runs.`};case void 0:return{available:!0,hint:`Whether the ${r} agent can take a message is not known here; the runner says if it cannot.`}}}function It(n){if(!n.trim())return"Write a message first.";if(new TextEncoder().encode(n).length>Qr)return"The message is too long: at most 8 KiB."}function ui(n){switch(n.kind){case"refused":return{sent:!1,message:n.message};case"result":return{sent:n.result.outcome==="injected",message:St(n.result)};case"timeout":return{sent:!0,message:n.lookupFailed?"Sent, but the answer could not be read. The run shows the message if it arrived.":"Sent. The runner has not answered yet; the run shows the message when it arrives."};case"cancelled":return{sent:!1,message:"Not sent."}}}var Ko="escurel:run-control",Qo="escurel:run-control-result";function st(n){let r=n.filter(s=>s.status==="online"),e=new Map,t=0,i=0;for(let s of r){t+=s.live_runs??0,i+=s.max_concurrent??0;for(let a of s.harnesses??[]){if(a.available===!1)continue;let d=a.name.trim().toLowerCase();if(!d)continue;let l=e.get(d);l?l.supports_inject!==!0&&a.supports_inject===!0&&e.set(d,a):e.set(d,a)}}return{onlineCount:r.length,onlineRunners:r,harnesses:[...e.values()],liveRuns:t,maxConcurrent:i}}function ot(n){let r=n.skill.trim();if(!r)throw new Error("A skill name is required to trigger a run.");let e=n.pageId?.trim(),t=n.harness?.trim(),i=n.model?.trim(),s=n.thinking,a=n.runnerLabel?.trim(),d=n.runnerId?.trim(),l=a||(d?d.startsWith("runner:")?d:it(d):void 0),p=n.title?.trim()||(e?W(e):"Started from the workbench"),h=n.body?.trim()||"Started from the workbench.",u={mode:n.mode,...t?{harness:t}:{},...i?{model:i}:{},...s?{thinking:s}:{}},v={};t&&(v.harness=t),l&&(v.labels=[l]);let f={manual:u,...v.harness||v.labels?{requires:v}:{},...n.extraProvenance??{}};return{label_skill:r,...e?{instance_page_id:e}:{},source:"workbench",mime:"text/plain",title:p,body:h,provenance:f}}function pi(n){let r=n.skill.trim(),e=n.planRunId.trim();if(!r)throw new Error("A skill name is required to approve a plan.");if(!e)throw new Error("Approving a plan needs the plan run id.");let t=n.pageId?.trim(),i=n.harness?.trim(),s=n.title?.trim()||(t?W(t):"Started from the workbench"),a=n.body?.trim()||"Started from the workbench.";return{label_skill:r,...t?{instance_page_id:t}:{},source:"workbench",mime:"text/plain",title:s,body:a,provenance:{manual:{mode:"run",...i?{harness:i}:{},approved_plan_run_id:e}}}}function Yo(n){let r={action:n.action};if(n.action==="cancel"||n.action==="retry"||n.action==="inject"){let t=n.runId.trim();if(!t)throw new Error(`${n.action} needs the run (a run id)`);r.run_id=t}if(n.action==="inject"){let t=It(n.text);if(t)throw new Error(`inject needs a message: ${t}`);r.text=n.text}else if(n.action==="requeue"){let t=n.eventId.trim();if(!t)throw new Error("requeue needs the dead-lettered event (an event id)");r.event_id=t}let e=n.reason?.trim();return e&&(r.reason=e),{label_skill:Ko,kind:"system",source:"workbench",mime:"application/json",body:JSON.stringify(r)}}async function er(n,r,e={}){if(!n.captureEvent||!n.listEvents)return{kind:"refused",message:"Run controls are not exposed by this transport."};let t;try{t=(await n.captureEvent(Yo(r))).event_id}catch(s){return{kind:"refused",message:s instanceof Error?s.message:String(s)}}let i="runId"in r?r.runId:void 0;return si({find:()=>ii(s=>n.listEvents({label_skill:Qo,newest_first:!0,include_system:!0,limit:50,...s?{cursor:s}:{}}),{eventId:t,action:r.action,...i?{runId:i}:{}}),now:e.now??Date.now,sleep:e.sleep??(s=>new Promise(a=>setTimeout(a,s))),timeoutMs:e.timeoutMs??3e4,intervalMs:e.intervalMs??500,cancelled:e.cancelled??(()=>!1)})}var hi="escurel-agent";function Yr(n,r){let e=new Set(r),t=n.is_admin===!0||n.role==="admin",i=s=>e.has(s);return{isAdmin:t,subject:n.subject,...typeof n.tenant=="string"?{tenant:n.tenant}:{},...typeof n.workspace=="string"?{workspace:n.workspace}:{},...typeof n.service=="string"?{service:n.service}:{},availableTools:[...e].sort((s,a)=>s.localeCompare(a)),hasRuns:i("list_events")||i("list_lineage")||i("get_run_tool_calls"),hasChat:i("list_messages")&&i("append_message"),hasAgents:i("list_instances")&&(i("usage_report")||i("list_runtimes")||i("list_events")),hasRuntimes:i("list_runtimes"),hasBackends:t&&(i("list_credentials")||i("list_endpoints")||i("validate_bindings")||i("list_packs")),hasWebhooks:t&&i("admin_webhook_deliveries"),hasInbox:i("list_inbox"),hasCaptureEvent:i("capture_event"),hasAssignEvent:i("assign_event"),hasDismissEvent:i("dismiss_event"),hasRunControl:i("capture_event")&&i("list_events")}}function Jr(n){return Array.isArray(n)?n.flatMap(r=>typeof r=="string"?[{name:r}]:r&&typeof r=="object"&&typeof r.name=="string"?[r]:[]):n&&typeof n=="object"&&Array.isArray(n.tools)?Jr(n.tools):[]}function gi(n){if(n&&typeof n=="object"){let r=n;if(r.isError){let t=(Array.isArray(r.content)?r.content:[]).find(s=>typeof s=="object"&&s!==null&&"text"in s&&typeof s.text=="string"),i=r.structuredContent;throw Yt({message:t?.text,code:i?.code},"MCP tool call failed")}if("structuredContent"in r&&r.structuredContent!==void 0)return r.structuredContent;if(Array.isArray(r.content)){let e=r.content.find(t=>typeof t=="object"&&t!==null&&"text"in t&&typeof t.text=="string");if(e)try{return JSON.parse(e.text)}catch{return e.text}}}return n}function fi(n,r){let e={q:n};return r&&(r.k!==void 0&&(e.k=r.k),r.granularity!==void 0&&(e.granularity=r.granularity),r.page_kind!==void 0&&(e.page_kind=r.page_kind),r.skill!==void 0&&r.skill!==""&&(e.skill=r.skill),r.filter!==void 0&&(e.filter=r.filter)),e}function mi(n,r,e){let t={skill_id:n};if(r&&(t.cursor=r),e){let i=Object.entries(e);i[0]&&(t.frontmatter_key=i[0][0],t.frontmatter_value=i[0][1])}return t}function vi(n="both"){return n==="inbound"||n==="in"?"in":n==="outbound"||n==="out"?"out":"both"}function bi(n,r){if(r&&typeof r=="object"){let e=r;if(Array.isArray(e.edges)){let s=[],a=[];for(let d of e.edges){if(!d||typeof d!="object")continue;let l=typeof d.src_page=="string"?d.src_page:void 0,p=typeof d.dst_page=="string"?d.dst_page:void 0,h=typeof d.link_skill=="string"?d.link_skill:void 0;p===n&&l&&l!==n?s.push({page_id:l,skill:h,direction:"inbound",link_type:"wikilink"}):l===n&&p?a.push({page_id:p,skill:h,direction:"outbound",link_type:"wikilink"}):l&&l!==n?s.push({page_id:l,skill:h,direction:"inbound",link_type:"wikilink"}):p&&p!==n&&a.push({page_id:p,skill:h,direction:"outbound",link_type:"wikilink"})}return{page_id:n,inbound:s,outbound:a}}let t=Array.isArray(e.inbound)?e.inbound:Array.isArray(e.backlinks)?e.backlinks:[],i=Array.isArray(e.outbound)?e.outbound:Array.isArray(e.links)?e.links:[];return{page_id:typeof e.page_id=="string"?e.page_id:n,inbound:t,outbound:i}}return{page_id:n,inbound:[],outbound:[]}}async function xi(n){if(n.getCapabilities)return n.getCapabilities();let[r,e]=await Promise.all([n.whoami().catch(()=>({subject:"local",is_admin:!1})),n.listTools().catch(()=>[])]);return Yr(r,e)}function Jo(){let r=globalThis.__TAURI__?.core?.invoke;if(!r)throw new Error("window.__TAURI__.core.invoke is not available");return r}var Te=class{constructor(r){this.workspace=r.workspace,this.invoke=r.invoke??Jo()}async rpc(r){try{return await this.invoke("mcp_call_cmd",r)}catch(e){throw Yt(e,"The Escurel daemon did not answer.")}}async callTool(r,e={}){let t=await this.rpc({workspace:this.workspace,method:"tools/call",params:{name:r,arguments:e}});return gi(t)}whoami(){return this.callTool("whoami")}async listTools(){return(await this.listToolDescriptors()).map(r=>r.name)}async listToolDescriptors(){let r=await this.rpc({workspace:this.workspace,method:"tools/list",params:{}});return Jr(r)}async getCapabilities(){let[r,e]=await Promise.all([this.whoami().catch(()=>({subject:"local",is_admin:!1})),this.listTools().catch(()=>[])]);return Yr(r,e)}async listSkills(){let r=await this.callTool("list_skills");return Array.isArray(r)?r:r?.skills??[]}listInstances(r,e,t){return this.callTool("list_instances",mi(r,e,t))}expand(r,e,t,i){let s={page_id:r};return e!==void 0&&(s.full=e),t!==void 0&&(s.raw=t),i&&(s.render_viz=!0),this.callTool("expand",s)}search(r,e){return this.callTool("search",fi(r,e))}resolve(r){return this.callTool("resolve",{wikilink:r})}async neighbours(r,e="both"){let t=await this.callTool("neighbours",{page_id:r,direction:vi(e)});return bi(r,t)}updatePage(r,e,t,i){return this.callTool("update_page",{page_id:r,content:e,base_sha256:t})}deletePage(r){return this.callTool("delete_page",{page_id:r})}async listDrafts(){let r=await this.callTool("list_drafts");return Array.isArray(r)?r:r?.drafts??[]}async getDraft(r){let e=await this.callTool("get_draft",{draft_id:r});return"draft"in e?e.draft:e}diffDraft(r){return this.callTool("diff_draft",{draft_id:r})}promoteDraft(r,e){return this.callTool("promote_draft",{draft_id:r,...e?.content?{content:e.content}:{}})}discardDraft(r){return this.callTool("discard_draft",{draft_id:r})}async listAgents(){return(await this.callTool("list_instances",{skill_id:hi,limit:100}))?.instances??[]}usageReport(r){return this.callTool("usage_report",{...r})}listRuntimes(){return this.callTool("list_runtimes",{})}listEvents(r){return this.callTool("list_events",{...r})}listInbox(r={}){return this.callTool("list_inbox",{...r})}captureEvent(r){return this.callTool("capture_event",{...r})}assignEvent(r,e){return this.callTool("assign_event",{event_id:r,instance_page_id:e})}dismissEvent(r){return this.callTool("dismiss_event",{event_id:r})}sendRunControl(r,e){return er(this,r,e)}listLineage(r){return this.callTool("list_lineage",{...r})}getRunToolCalls(r){return this.callTool("get_run_tool_calls",{...r})}async fetchRunTranscript(r){let e=await this.callTool("fetch_blob",{run_id:r});return e&&typeof e=="object"&&"blob"in e?e:{blob:null}}listMessages(r){return this.callTool("list_messages",{...r})}appendMessage(r){return this.callTool("append_message",{...r})}listCredentials(){return this.callTool("list_credentials",{})}listEndpoints(){return this.callTool("list_endpoints",{})}validateEndpoints(){return this.callTool("validate_endpoints",{})}validateBindings(){return this.callTool("validate_bindings",{})}queryInstance(r){return this.callTool("query_instance",{...r})}listPacks(){return this.callTool("list_packs",{})}listWebhookDeliveries(r){return this.callTool("admin_webhook_deliveries",r!==void 0?{limit:r}:{})}};var Xo={attribute:!0,type:String,converter:xt,reflect:!1,hasChanged:Gt},Zo=(n=Xo,r,e)=>{let{kind:t,metadata:i}=e,s=globalThis.litPropertyMetadata.get(i);if(s===void 0&&globalThis.litPropertyMetadata.set(i,s=new Map),t==="setter"&&((n=Object.create(n)).wrapped=!0),s.set(e.name,n),t==="accessor"){let{name:a}=e;return{set(d){let l=r.get.call(this);r.set.call(this,d),this.requestUpdate(a,l,n,!0,d)},init(d){return d!==void 0&&this.C(a,void 0,n,d),d}}}if(t==="setter"){let{name:a}=e;return function(d){let l=this[a];r.call(this,d),this.requestUpdate(a,l,n,!0,d)}}throw Error("Unsupported decorator location: "+t)};function k(n){return(r,e)=>typeof e=="object"?Zo(n,r,e):((t,i,s)=>{let a=i.hasOwnProperty(s);return i.constructor.createProperty(s,t),a?Object.getOwnPropertyDescriptor(i,s):void 0})(n,r,e)}function m(n){return k({...n,state:!0,attribute:!1})}function rr(n){let r=[];for(let e of n??[])e.kind!=="event"||!e.event||!e.label.trim()||r.push({skill:C(e.event,100),label:C(e.label,80)});return r}var yi=200,ea=40,Xr=500,ta=100,ra=50,na=4e3;function ir(n){return n==null?"":typeof n=="string"?C(n,Xr):typeof n=="number"||typeof n=="boolean"?String(n):C(JSON.stringify(n)??"",Xr)}var nr=n=>n&&typeof n=="object"&&!Array.isArray(n)?n:void 0;function ia(n){let r=nr(n);return r?{code:typeof r.code=="string"?r.code:"source_unavailable",message:typeof r.message=="string"?C(r.message,Xr):ir(n)}:{code:"source_unavailable",message:ir(n)}}function ki(n,r){if(r==="document"){let s=n.blocks??[],a=s.slice(0,ra).map(l=>({anchor:C(String(l.anchor),80),text:oe(String(l.content),na)})),d=typeof n.chunks_total=="number"?n.chunks_total:s.length;return{kind:"document",readOnly:!0,chunks:a,total:d,truncated:n.chunks_truncated===!0||d>a.length}}let e=nr(n.backend_projection);if(!e)return;let t=typeof e.view=="string"?e.view:typeof e.source=="string"?e.source:"";if(e.issue!==void 0)return{kind:"issue",readOnly:!0,source:t,...ia(e.issue)};if(Array.isArray(e.rows)){let s=e.rows.length>yi,a=e.rows.slice(0,yi).map(l=>nr(l)??{}),d=[];for(let l of a)for(let p of Object.keys(l))d.length<ea&&!d.includes(p)&&d.push(p);return{kind:"rows",readOnly:!0,source:t,columns:d.map(l=>C(l,80)),rows:a.map(l=>d.map(p=>ir(l[p]))),truncated:e.truncated===!0||s}}let i=nr(e.fields);if(i)return{kind:"fields",readOnly:!0,source:t,fields:Object.entries(i).slice(0,ta).map(([s,a])=>({name:C(s,80),value:ir(a)}))}}function sr(n){switch(n){case"markdown":return"Pages in this knowledge base";case"sql_view":return"SQL table";case"openapi":return"REST API";case"mcp":return"MCP tool";case"document":return"Uploaded documents";default:return n}}function wi(n){let r=/^P(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?)?$/.exec(n.trim());if(!r||n.trim()==="P"||n.trim().endsWith("T"))return;let t=["year","month","week","day","hour","minute"].map((i,s)=>{let a=Number(r[s+1]??0);return a>0?`${a} ${i}${a===1?"":"s"}`:""}).filter(Boolean);return t.length?t.join(" "):void 0}var or=864e5;function sa(n){let r=/^P(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:(\d+)S)?)?$/.exec(n.trim());if(!r||n.trim()==="P"||n.trim().endsWith("T"))return;let e=t=>Number(r[t]??0);return e(1)*365*or+e(2)*30*or+e(3)*7*or+e(4)*or+e(5)*36e5+e(6)*6e4+e(7)*1e3}var _i=/^\d{4}-\d{2}-\d{2}$/,$i=n=>{if(!n)return;let r=Date.parse(_i.test(n.trim())?`${n.trim()}T00:00:00Z`:n);return Number.isNaN(r)?void 0:r};function ar(n,r){let e=[],t=h=>typeof h=="string"?C(h,80):"",i=t(n.verified),s=t(n.generated),a=t(n.status),d=t(n.stale_after),l=!1;if(d){let h=sa(d),u=$i(i);if(h!==void 0&&u!==void 0)l=u+h<r;else if(h===void 0){let v=$i(d);v!==void 0&&(l=v<r)}}l&&e.push("stale"),i&&e.push(`verified ${i}`),s&&e.push(_i.test(s)?`generated ${s}`:`generated by ${s}`),a&&e.push(`status ${a}`),d&&e.push(`stale after ${wi(d)??d}`);let p=Array.isArray(n.sources)?n.sources.length:0;return p&&e.push(`${p} ${p===1?"source":"sources"}`),{facts:e,stale:l}}var dr=n=>typeof n=="object"&&n!==null&&!Array.isArray(n);function Si(n){if(!dr(n)||n.instances!=="rows")return;let r=dr(n.linked)?n.linked:{},e=dr(n.issue)?n.issue:typeof n.issue=="string"?{code:"source_unavailable",message:n.issue}:void 0,t={sourceFields:dr(n.source)?Object.keys(n.source):[],linked:{enabled:r.enabled===!0,exists:r.exists===!0,orphan:r.orphan===!0}};return typeof n.fetched_at=="string"&&(t.fetchedAt=n.fetched_at),n.trust==="external"&&(t.external=n.kind==="mcp"?"MCP":"REST"),(n.trust==="external"||n.writable_via==="write_back")&&(typeof n.etag=="string"&&(t.etag=n.etag),Array.isArray(n.writable_columns)&&(t.writableColumns=n.writable_columns.filter(i=>typeof i=="string"))),e&&typeof e.code=="string"&&typeof e.message=="string"&&(t.issue={code:e.code,message:e.message}),t}function lr(n,r){if(!n)return!1;if(n.sourceFields.includes(r.name))return!0;let e=n.issue?.code==="source_unavailable"&&n.sourceFields.length===0,t=r.value===void 0||r.value===null||r.display==="";return e&&t}var oa=new Set(["kind","type","skill","id","backend_ref"]),aa=["title","name","subject","label"];function Et(n){let r=n.replace(/[-_]+/g," ").trim();return r.charAt(0).toUpperCase()+r.slice(1)}function Ri(n,r,e=Date.now()){let t=n.frontmatter??{},i=ar(r,e),s=n.page?.slug??n.page?.page_id.split("/").pop()?.replace(/\.md$/,"")??"",a=aa.map(f=>t[f]).find(f=>typeof f=="string"&&f.trim())??s,l=(r.fields?.length?r.fields:Object.keys(t).filter(f=>!oa.has(f)).map(f=>({name:f,kind:"string",required:!1}))).map(f=>pa(f,t[f.name])),p=typeof t.summary=="string"?t.summary:void 0,h=r.autonomy==="auto"||r.autonomy==="confirm"?r.autonomy:"review",u=rr(r.actions).filter(f=>f.skill==="evolve_validate"?t.next_validation_action==="evolve_validate_winner"&&(t.status==="completed"||t.status==="finished")&&typeof t.best_program_id=="number"&&Number.isSafeInteger(t.best_program_id)&&!!n.content_sha256:f.skill==="evolve_publish_candidate"?t.next_candidate_action==="evolve_publish_candidate"&&t.status==="passed"&&t.effective_passed===!0&&typeof t.winner_program_id=="number"&&Number.isSafeInteger(t.winner_program_id)&&typeof t.report_sha256=="string"&&/^[a-f0-9]{64}$/i.test(t.report_sha256)&&!!n.content_sha256:f.skill==="evolve_compare"?t.status==="requested"&&t.next_comparison_action==="evolve_compare"&&typeof t.experiment=="string"&&t.experiment!==""&&!!n.content_sha256:!0),v=Si(n.backend_projection);return{pageId:n.page?.page_id??"",contentSha256:n.content_sha256,title:a,skill:{id:r.id,description:r.description,summary:r.summary,autonomy:h,layer:r.layer,readOnly:r.layer!=="overlay",backend:r.backend.kind,...i.facts.length?{facts:i.facts}:{},...i.stale?{stale:!0}:{}},fields:l,...da(n,r),summary:p,body:n.body,lastWrittenBy:n.page?.last_written_by,editable:!1,actions:u,...v?{source:v}:{},...n.rendered_viz?.length?{renderedViz:n.rendered_viz}:{}}}function da(n,r){let e=ki(n,r.backend.kind);return{...e?{preview:e}:{},...r.resource?{resource:r.resource}:{}}}var la=/\[\[([A-Za-z0-9_.-]+)::([A-Za-z0-9_./-]+)(?:[#@|][^\]]*)?\]\]/g,ca=/^([A-Za-z0-9_.-]+)::([A-Za-z0-9_./-]+)$/;function ua(n){let r=[],e=new Set,t=(s,a)=>{let d=`[[${s}::${a}]]`;e.has(d)||(e.add(d),r.push({skill:s,id:a,wikilink:d}))},i=(s,a)=>{if(Array.isArray(s))return void s.forEach(p=>i(p,!0));if(typeof s!="string")return;let d=[...s.matchAll(la)];if(d.length)return void d.forEach(p=>t(p[1],p[2]));let l=a?ca.exec(s.trim()):null;l&&t(l[1],l[2])};return i(n,!1),r}function pa(n,r){let e=n.render??ha(n.kind),t={name:n.name,label:n.label??n.name,kind:n.kind,render:e,required:n.required,value:r,display:ga(n.kind,e,r),values:n.values},i=ua(r);return i.length&&(t.links=i,t.display=i.map(s=>s.id).join(", ")),t}function ha(n){switch(n){case"date":case"datetime":case"link":return n;case"enum":return"badge";default:return"text"}}function ga(n,r,e){return e==null?"":n==="bool"||typeof e=="boolean"?e?"yes":"no":r==="money"&&typeof e=="number"?new Intl.NumberFormat("en-US",{minimumFractionDigits:2,maximumFractionDigits:2}).format(e):typeof e=="number"?String(e):typeof e=="string"?e:Array.isArray(e)&&e.every(t=>typeof t=="string"||typeof t=="number")?e.join(", "):JSON.stringify(e)}function cr(n){if(n==null)return"";if(typeof n=="string")return n;if(typeof n=="number"||typeof n=="boolean")return String(n);try{return JSON.stringify(n)}catch{return String(n)}}function Ti(n){return n==null}function ur(n){let r=(n.frontmatter_changes??[]).map(t=>{let i=Ti(t.from),s=Ti(t.to);return i&&!s?{key:t.key,kind:"added",toText:cr(t.to)}:!i&&s?{key:t.key,kind:"removed",fromText:cr(t.from)}:{key:t.key,kind:"changed",fromText:cr(t.from),toText:cr(t.to)}}),e=(n.block_changes??[]).map(t=>({anchor:t.anchor||"(body)",kind:t.kind||"replace",preview:t.preview??"",truncated:[...t.preview??""].length>=280}));return{isNewPage:!n.exists,baseMoved:!!n.base_moved,frontmatterChanges:r,blockChanges:e,hasChanges:r.length>0||e.length>0,truncated:e.some(t=>t.truncated)}}var Ct=new Set(["kind","skill","id","backend_ref","page_kind","base_version"]);function fa(n){let r=String(n??"").replace(/^\uFEFF/,""),e=/^---\r?\n([\s\S]*?)\r?\n---(?:\r?\n|$)/.exec(r);return e?{frontmatter:e[1]??"",body:r.slice(e[0].length)}:{frontmatter:"",body:r}}function ma(n){let r=n.trim();return r.length>=2&&r.startsWith('"')&&r.endsWith('"')?r.slice(1,-1).replace(/\\"/g,'"').replace(/\\\\/g,"\\"):r.length>=2&&r.startsWith("'")&&r.endsWith("'")?r.slice(1,-1).replace(/''/g,"'"):r}function va(n){if(!n)return[];let r=[],e=n.split(/\r?\n/);for(let t of e){if(!t.trim()||/^\s/.test(t)||t.trimStart().startsWith("#"))continue;let i=/^([A-Za-z0-9_-]+):[ \t]*(.*)$/.exec(t);if(!i)continue;let s=i[1]??"",a=ma(i[2]??"");s&&a&&r.push({key:s,value:a})}return r}function ba(n){let r=n.trim().replace(/[_-]+/g," ");return r?r.charAt(0).toUpperCase()+r.slice(1):"Page"}function xa(n,r){let e=r.find(s=>s.key==="skill")?.value;if(e)return e;let t=String(n??"").replace(/\\/g,"/").split("/").filter(Boolean),i=t.indexOf("instances");return i>=0&&t[i+1]?t[i+1]:"page"}function Zr(n){return n.toLowerCase().endsWith("_eur")?`${n.slice(0,-4).replace(/[_-]+/g," ").replace(/\b\w/g,r=>r.toUpperCase())} (EUR)`:n.replace(/[_-]+/g," ").replace(/\b\w/g,r=>r.toUpperCase())}function Fe(n,r){if(!r)return"";if(n.toLowerCase().endsWith("_eur")){let e=r.trim().replace(/,/g,"");if(/^-?\d+(\.\d+)?$/.test(e)){let t=Number(e);if(Number.isFinite(t))return`\u20AC${t.toLocaleString("en-US",{maximumFractionDigits:2})}`}}return r}function ya(n){let r=n.toLowerCase();return r==="insert"||r==="add"||r==="added"?"Added":r==="delete"||r==="remove"||r==="removed"?"Removed":"Updated"}function ka(n){let r=String(n??"");return(r.replace(/\\/g,"/").split("/").pop()??r).replace(/\.md$/i,"")}function wa(n){return n.kind==="changed"?`${n.key} (${n.fromText||"\u2014"} \u2192 ${n.toText||"\u2014"})`:n.kind==="added"?`${n.key}`:n.kind==="removed"?`removes ${n.key}`:n.key}function $e(n,r,e){let{frontmatter:t,body:i}=fa(n.content??""),s=va(t),a=xa(n.target_page_id,s),d=ba(a),l=s.find(F=>F.key==="title"||F.key==="name")?.value,p=/^#[ \t]+(.+)$/m.exec(i)?.[1]?.trim(),h=l||p||ka(n.target_page_id),u=r?ur(r):void 0,v=u?u.isNewPage:!n.base_sha256,f=!!u?.baseMoved,x=f?"conflict":v?"create":"update",y=f?"Merge check needed":v?`New ${d}`:`Update ${d}`,w=v?"Approve & Create":"Approve & Apply",b=s.find(F=>F.key==="summary")?.value?.trim(),_=!!(v&&b),T=[],E=[];if(u&&!v)for(let F of u.frontmatterChanges)Ct.has(F.key)?T.push(F):E.push({key:F.key,label:Zr(F.key),kind:F.kind,fromText:F.fromText,toText:F.toText});else for(let F of s)F.key==="title"||F.key==="name"||_&&F.key==="summary"||(Ct.has(F.key)?T.push({key:F.key,kind:"added",toText:F.value}):E.push({key:F.key,label:Zr(F.key),kind:"value",toText:F.value}));let z=(u?.blockChanges??[]).map(F=>({kind:F.kind,kindLabel:ya(F.kind),anchor:F.anchor==="(body)"?"Body text":Zr(F.anchor),preview:F.preview,truncated:F.truncated})),O;if(_&&b)O=b;else if(v){let F=E.length===0?"":` with ${E.length} field${E.length===1?"":"s"}`;O=`Creates a new ${d}${F}.`}else if(E.length===0&&z.length===0)O=e?`Updates ${e}.`:`Updates an existing ${d}.`;else{let F=[],se=E.filter(ve=>ve.kind==="changed");se.length===1?F.push(`Changes ${wa(se[0])}`):E.length>0&&F.push(`Updates ${E.length} field${E.length===1?"":"s"}`),z.length>0&&F.push(`${F.length?"and ":"Updates "}${z.length} section${z.length===1?"":"s"}`),O=`${F.join(" ")}.`}let X=v?"preview":z.length>0||E.length>0?"changes":"preview";return{verdict:x,verdictLabel:y,approveLabel:w,headline:h,skillLabel:d,targetTitle:e,effectSummary:O,reason:(n.reason??"").trim(),isNewPage:v,baseMoved:f,truncated:!!u?.truncated,keyFields:E,boilerplateFields:T,renderedBody:i.trim(),blockChanges:z,defaultTab:X}}var $a=["JAN","FEB","MAR","APR","MAY","JUN","JUL","AUG","SEP","OCT","NOV","DEC"],_a=["SUN","MON","TUE","WED","THU","FRI","SAT"],Sa=["Sun","Mon","Tue","Wed","Thu","Fri","Sat"],Ra=366;function At(n,r,e,t){let i=new Set,s=a=>{let d=t?.indexOf(a.toUpperCase())??-1;return d>=0?d+(r===1?1:0):/^\d+$/.test(a)?Number(a):void 0};for(let a of n.split(",")){let[d,l]=a.split("/"),p=l===void 0?1:/^\d+$/.test(l)?Number(l):0;if(!d||p<1)return;let h,u;if(d==="*")[h,u]=[r,e];else if(d.includes("-")){let[v,f]=d.split("-");[h,u]=[s(v??""),s(f??"")]}else h=s(d),u=l===void 0?h:e;if(h===void 0||u===void 0||h<r||u>e||h>u)return;for(let v=h;v<=u;v+=p)i.add(v)}return{values:i,any:n.startsWith("*")}}function Ai(n){let r=/^\s*(?:CRON_TZ=(\S+)\s+)?(.*?)\s*$/.exec(n);if(!r||!r[2])return;let e=r[1]??"UTC",t=r[2],i=t.split(/\s+/);if(i.length!==5)return{zone:e,expr:t};let[s,a,d,l,p]=[At(i[0],0,59),At(i[1],0,23),At(i[2],1,31),At(i[3],1,12,$a),At(i[4],0,7,_a)];return!s||!a||!d||!l||!p?{zone:e,expr:t}:(p.values.has(7)&&p.values.add(0),{zone:e,expr:t,cron:{zone:e,expr:t,minute:s,hour:a,dom:d,month:l,dow:p}})}var Pi=n=>["UTC","Etc/UTC","Z","GMT","Etc/GMT"].includes(n);function Ta(n,r){let e=Ai(n)?.cron;if(!e||!Pi(e.zone))return;let t=new Date(r.getTime());t.setUTCSeconds(0,0);let i=Date.UTC(t.getUTCFullYear(),t.getUTCMonth(),t.getUTCDate()),s=[...e.hour.values].sort((d,l)=>d-l),a=[...e.minute.values].sort((d,l)=>d-l);for(let d=0;d<=Ra;d+=1){let l=new Date(i+d*864e5);if(!e.month.values.has(l.getUTCMonth()+1))continue;let p=e.dom.values.has(l.getUTCDate()),h=e.dow.values.has(l.getUTCDay());if(e.dom.any||e.dow.any?p&&h:p||h)for(let v of s)for(let f of a){let x=l.getTime()+v*36e5+f*6e4;if(x>r.getTime())return new Date(x)}}}var Ii=n=>String(n).padStart(2,"0");function Ei(n,r){let e=`${Ii(n.getUTCHours())}:${Ii(n.getUTCMinutes())} UTC`,t=Math.floor((Date.UTC(n.getUTCFullYear(),n.getUTCMonth(),n.getUTCDate())-Date.UTC(r.getUTCFullYear(),r.getUTCMonth(),r.getUTCDate()))/864e5);return t===0?e:t<7?`${Sa[n.getUTCDay()]} ${e}`:`${n.toISOString().slice(0,10)} ${e}`}var Ci="schedule blocked";function Mi(n,r){let e=typeof n.schedule=="string"?C(n.schedule,120):"",t=e?Ai(e):void 0;if(!t)return;if(n.schedule_invalid===!0)return{hint:Ci,detail:`Schedule blocked: the schedule ${e} cannot be read, so the runner fires nothing. Fix the expression; validate names the problem.`};if(n.schedule_budget?.invalid===!0)return{hint:Ci,detail:"Schedule blocked: schedule_budget.runs_per_day must be a positive integer, so the runner fires nothing."};let i=Ta(e,r),s=n.schedule_budget?.runs_per_day,a=[`Runs on its own on the schedule ${t.expr} (${t.zone}).`,i?`Next run: ${i.toISOString().slice(0,10)} ${Ei(i,i)}.`:t.cron&&!Pi(t.zone)?"Next run not shown for zoned schedules.":"",typeof s=="number"&&s>0?`At most ${s} ${s===1?"run":"runs"} a day; a window past that is skipped and recorded.`:""].filter(Boolean).join(" ");return{hint:i?`scheduled \xB7 next ${Ei(i,r)}`:"scheduled",detail:a}}var Fi=10,Ia=8;function Ie(n){let r=n.trim().toLowerCase();return r==="escurel"||r.startsWith("escurel-")}function Ea(n){return n==="auto"?"applied without review":n==="confirm"?"agent asks you first":"wait for your approval"}function Ca(n){let r=[];return n.kind==="link"?r.push(n.target_skill?`link to ${C(n.target_skill,80)}`:"link"):n.kind==="enum"&&n.values?.length?r.push(`one of ${n.values.slice(0,50).map(e=>C(String(e),60)).join(", ")}`):r.push(C(String(n.kind),40)),(n.min!==void 0||n.max!==void 0)&&r.push(`${n.min??""}\u2026${n.max??""}`),r.join(", ")}function Aa(n){if(n.fields?.length)return n.fields.map(e=>({name:C(e.name,80),label:C(e.label?.trim()||Et(e.name),80),required:e.required,detail:Ca(e),...e.description?{description:C(e.description,600)}:{}}));let r=new Set(n.required_frontmatter);return[...n.required_frontmatter,...n.optional_frontmatter].map(e=>({name:C(e,80),label:C(Et(e),80),required:r.has(e),detail:"text"}))}function Pa(n){let r=n.frontmatter??{};for(let e of["title","name","subject","label"]){let t=r[e];if(typeof t=="string"&&t.trim())return C(t,160)}return W(n.page_id)}function Ma(n){return n==="inbox"?"waiting":n==="processed"?"done":n}function Di(n){let r=n.at?Date.parse(n.at):NaN;return Number.isNaN(r)?0:r}function Li(n,r,e,t=Date.now()){let i=ar(n,t),s=[];n.role&&s.push({label:"Role",value:C(n.role,80)}),n.folder&&s.push({label:"Folder",value:C(n.folder,200)}),n.tags?.length&&s.push({label:"Tags",value:C(n.tags.slice(0,30).join(", "),300)}),s.push({label:"Data from",value:sr(n.backend.kind),hint:"Where the records of this skill are stored or read from."}),s.push({label:"Agent changes",value:Ea(n.autonomy),hint:"What happens to a change an agent proposes to a record of this skill (its autonomy setting)."}),n.layer!=="overlay"&&s.push({label:"Shared from",value:C(String(n.layer),40),hint:"This skill comes from a shared skill pack and is read-only here."}),n.resource&&s.push({label:"Describes",value:C(n.resource,300)});let a=Mi(n,new Date(t));a&&s.push({label:"Schedule",value:a.detail,hint:"The runner starts this skill by itself at these times; no event is needed."});let d=[...e].sort((l,p)=>Di(p)-Di(l)||p.event_id.localeCompare(l.event_id)).slice(0,Ia).map(l=>({rootEventId:l.root_event_id??l.event_id,...l.run_id?{runId:l.run_id}:{},title:C(l.title??"",160)||"Untitled event",at:l.at,state:C(Ma(l.status),40),...l.instance_page_id?{pageId:l.instance_page_id}:{}}));return{id:n.id,pageId:`markdown/skills/${n.id}.md`,title:C(n.title?.trim()||Et(n.id),160),description:C(n.description??"",1e3),...n.summary?{summary:C(n.summary,1e3)}:{},readOnly:n.layer!=="overlay",stale:i.stale,provenance:i.facts,facts:s,fields:Aa(n),actions:rr(n.actions),...n.actions?.length?{declaredActions:n.actions.map(l=>({name:C(l.name,80),kind:C(l.kind,40),label:C(l.label?.trim()||Et(l.name),80),...l.event?{event:C(l.event,100)}:{},...l.prompt?{prompt:C(l.prompt,300)}:{}}))}:{},instances:{items:r.slice(0,Fi).map(l=>({pageId:l.page_id,title:Pa(l)})),more:r.length>Fi},runs:d}}var Fa=/^(\d{4}-\d\d-\d\d)[ T](\d\d:\d\d:\d\d)(?:\.(\d+))?(Z|[+-]\d\d:?\d\d)?$/;function J(n){if(typeof n!="string")return;let r=Fa.exec(n.trim());if(!r)return;let[,e,t,i,s]=r,a=(i??"").slice(0,3).padEnd(3,"0"),d=new Date(`${e}T${t}.${a}${s??"Z"}`);return Number.isNaN(d.getTime())?void 0:d}function pe(n){return J(n)?.toISOString()}var Pt=n=>String(n).padStart(2,"0");function en(n){let r=J(n);return r?`${Pt(r.getUTCHours())}:${Pt(r.getUTCMinutes())}:${Pt(r.getUTCSeconds())}`:""}function re(n){let r=J(n);return r?`${r.toISOString().slice(0,10)} ${en(n)} UTC`:""}var Da=["Jan","Feb","Mar","Apr","May","Jun","Jul","Aug","Sep","Oct","Nov","Dec"];function De(n){let r=J(n);return r?`${Da[r.getUTCMonth()]??""} ${r.getUTCDate()}, ${Pt(r.getUTCHours())}:${Pt(r.getUTCMinutes())}`:""}function pr(n,r){let e=J(n),t=J(r);return!e||!t?"":at(t.getTime()-e.getTime())}function at(n,r={}){let e=Math.max(0,Math.round(n));if(e<1e3)return`${e} ms`;if(r.tenths&&e<1e4&&e%1e3!==0)return`${(e/1e3).toFixed(1).replace(/\.0$/,"")} s`;let t=Math.round(e/1e3);if(t<60)return`${t} s`;let i=t%60;return i?`${Math.floor(t/60)} min ${i} s`:`${Math.floor(t/60)} min`}function hr(n,r=new Date){let e=J(n);if(!e)return"";let t=Math.max(0,Math.floor((r.getTime()-e.getTime())/6e4));if(t<1)return"just now";if(t<60)return`${t} min ago`;let i=Math.floor(t/60);return i<24?`${i} h ago`:`${Math.floor(i/24)} d ago`}var Bi={review:"Its changes need your approval.",auto:"Its changes are applied without review.",confirm:"It asks you to confirm before it acts."};function zi(n){let r=[],e=n.runnerDisplayName?.trim()||n.runnerId?.trim(),t=[n.model?.trim(),n.thinking?.trim()].filter(Boolean).join(" \xB7 ");return n.harness?r.push(`Run by the ${n.harness} agent${t?` (${t})`:""}${e?` on ${e}`:""}.`):e&&r.push(`Run on ${e}${t?` (${t})`:""}.`),n.autonomy&&Bi[n.autonomy]&&r.push(Bi[n.autonomy]),typeof n.depth=="number"&&n.depth>0&&r.push(`Follow-up level ${n.depth}.`),r.join(" ")}var La=new Set(["running","planned"]);function Oi(n){return La.has(n)?"Starting\u2026":"No attempts were recorded."}function Ni(n){return n==="running"||n==="planned"?"The agent has not reported a plan yet.":"No plan was recorded."}function Hi(n){switch(n){case"processed":return"check";case"running":return"sync";case"failed":case"dead_letter":return"cross";default:return"warn"}}function ye(n){switch(n){case"processed":return"done";case"dead_letter":return"gave up";case"planned":return"plan ready";default:return n.replaceAll("_"," ")}}var Ba=new Set(["run-started","run-finished","run-planned","run-failed","run-cancelled","run-dead-letter","run-progress","run-heartbeat","run-attempt","run-inject"]);function za(n){return n.length>6?n.slice(-6):n}function Oa(n){return n.label_skill==="escurel:run"}function rn(n,r){for(let e of n){if(Oa(e))continue;let t=(e.title??"").trim();if(t&&!Ba.has(t.toLowerCase())&&t!==r)return t}for(let e of n){let t=e.provenance?.runner;if(typeof t?.skill=="string"&&t.skill.trim()&&!t.skill.startsWith("escurel:"))return t.skill.trim();let i=e.provenance?.manual;if(typeof i?.skill=="string"&&i.skill.trim()&&!i.skill.startsWith("escurel:"))return i.skill.trim()}for(let e of n)if(e.label_skill&&!e.label_skill.startsWith("escurel:"))return e.label_skill;return"Run"}function Ye(n){let r=new Map,e=[];for(let t of n){let i=typeof t.run_id=="string"&&t.run_id.trim()?t.run_id.trim():void 0;if(!i)continue;let s=r.get(i);s?s.push(t):(r.set(i,[t]),e.push(i))}return e.map(t=>{let i=r.get(t),s=i[0],a=i.find(f=>f.label_skill==="escurel:run"&&f.title==="run-finished"),d=a?Mt(a):{},l=qi(i),p=H(d.harness)??Le(i,"harness")??fr(i,"harness"),h=H(d.model)??Le(i,"model")??fr(i,"model"),u=H(d.thinking)??Le(i,"thinking")??fr(i,"thinking"),v=H(d.runner_id)??Le(i,"runner_id");return{runId:t,shortId:za(t),title:rn(i,t),status:ye(l),rawStatus:l,...p?{harness:p}:{},...h?{model:h}:{},...u?{thinking:u}:{},...v?{runnerId:v}:{},...s.at?{at:s.at}:{}}})}function Mt(n){try{let r=JSON.parse(n.body??"{}");return r!==null&&typeof r=="object"&&!Array.isArray(r)?r:{}}catch{return{}}}function H(n){return typeof n=="string"?C(n,400):void 0}function gr(n){return typeof n=="string"?oe(n,8e3):void 0}function ne(n){return typeof n=="number"&&Number.isFinite(n)?n:void 0}function tn(n){if(!Array.isArray(n))return;let r=new Set(["pending","in_progress","completed","blocked"]),e=n.flatMap(t=>{if(t===null||typeof t!="object")return[];let i=t;return typeof i.step!="string"||!r.has(i.status)?[]:[{step:C(i.step,300),status:i.status}]});return e.length?e:void 0}function Na(n){if(n===null||typeof n!="object")return;let r=n,e=ne(r.input_tokens),t=ne(r.output_tokens);if(e===void 0&&t===void 0)return;let i=ne(r.cost_usd),s=H(r.model);return{inputTokens:e??0,outputTokens:t??0,...i!==void 0?{costUsd:i}:{},...s?{model:s}:{}}}function Ha(n){if(n===null||typeof n!="object")return;let r=n;if(!(typeof r.sha256!="string"||!r.sha256))return{records:ne(r.records)??0,bytes:ne(r.bytes)??0}}function qi(n,r){let e=n.find(i=>i.label_skill==="escurel:run"&&i.title==="run-finished");return(H(e?Mt(e).status:void 0)??H(r)??"running").trim().toLowerCase()}function Le(n,r){for(let e of n){let t=e.provenance?.runner;if(t&&typeof t=="object"){let i=H(t[r]);if(i)return i}}}function fr(n,r){for(let e of n){let t=e.provenance?.manual;if(t&&typeof t=="object"){let i=H(t[r]);if(i)return i}}}function Vi(n,r){let e,t,i=Number.NEGATIVE_INFINITY,s=-1,a={},d=[],l=new Map;for(let[b,_]of r.entries()){if(_.label_skill!=="escurel:run")continue;let T=Mt(_);if(_.title==="run-inject"){let E=ne(T.n);if(E!==void 0&&typeof T.text=="string"&&!l.has(E)){let z=H(T.requested_by),O=pe(_.at);l.set(E,{n:E,text:oe(T.text,8192),...z?{requestedBy:z}:{},...O?{at:O}:{}})}}else if(_.title==="run-attempt"){let E=ne(T.attempt);E!==void 0&&d.push({n:E,startedAt:pe(T.started_at),endedAt:pe(T.ended_at),outcome:typeof T.outcome=="string"&&T.outcome.length>0?oi(T.outcome,80):"unknown",error:gr(T.error)})}else if(_.title==="run-progress"){let E=tn(T.plan),z=gr(T.note),O=J(_.at)?.getTime()??Number.NEGATIVE_INFINITY;(E||z)&&(O>i||O===i&&b>s)&&(E&&(e=E),z!==void 0&&(t=z),i=O,s=b)}else _.title==="run-finished"&&(a=T)}d.sort((b,_)=>b.n-_.n);let p=Na(a.usage),h=Ha(a.transcript),u=qi(r,n?.state),v=["failed","dead_letter"].includes(u)&&[...new Set([H(a.reason),H(a.error),d.at(-1)?.error].map(b=>b?.trim()??"").filter(Boolean))].join(" \u2014 ")||void 0,f=r.filter(b=>b.label_skill==="escurel:run").map(b=>b.provenance?.runner?.skill_revision).find(b=>b&&typeof b=="object"),x=H(f?.page_id),y=H(f?.sha256),w=x&&y&&/^[a-f0-9]{64}$/.test(y)?{pageId:x,sha256:y,...f?.hash_kind==="stored_markdown"||f?.hash_kind==="effective_skill"?{hashKind:f.hash_kind}:{},...H(f?.version)?{version:H(f?.version)}:{}}:void 0;return{...w?{skillRevision:w}:{},runId:n?.id??r.find(b=>b.label_skill==="escurel:run"&&b.run_id!==null)?.run_id??"",status:u,tone:["failed","dead_letter","cancelled"].includes(u)?"failed":["running","processed","planned"].includes(u)?"run":"neutral",harness:H(n?.harness)??H(a.harness)??Le(r,"harness"),model:H(n?.model)??H(a.model)??Le(r,"model"),...(()=>{let b=H(n?.thinking)??H(a.thinking)??Le(r,"thinking")??fr(r,"thinking");return b?{thinking:b}:{}})(),...(()=>{let b=H(n?.runner_id)??H(a.runner_id)??Le(r,"runner_id");return b?{runnerId:b}:{}})(),autonomy:H(n?.autonomy)??H(a.autonomy),targetPageId:H(n?.target_page_id)??H(a.target_page_id),traceId:H(n?.trace_id)??H(a.trace_id),producedPageId:H(a.produced_instance),startedAt:pe(n?.started_at)??pe(a.started_at),finishedAt:pe(n?.finished_at)??pe(a.finished_at),depth:ne(n?.depth)??ne(a.depth),attempts:d,maxAttempts:ne(n?.max_attempts)??ne(a.max_attempts),plan:tn(a.plan)??e??tn(n?.plan)??[],...t?{planNote:t}:{},summary:gr(n?.summary)??gr(a.summary),...v?{failure:v}:{},toolCallCount:ne(n?.tool_calls)??ne(a.tool_calls),calls:[],nextAfter:null,...p?{usage:p}:{},...h?{transcript:h}:{},injections:[...l.values()].sort((b,_)=>b.n-_.n)}}var qa=2200;function Va(n){let r=i=>typeof i=="string"&&i!==""?oe(i,qa):void 0,e=r(n.args_summary),t=r(n.result_summary);return{...e!==void 0?{argsSummary:e}:{},...t!==void 0?{resultSummary:t}:{}}}function Wa(n){return{seq:n.seq,tool:C(String(n.tool??""),120),status:C(String(n.status??""),60),errorCode:n.error_code==null?n.error_code:C(String(n.error_code),80),durationMs:ne(n.duration_ms)??0,bytes:{request:ne(n.request_bytes)??0,response:ne(n.response_bytes)??0},at:pe(n.at)??n.at,...Va(n),...ja(n)}}function nn(n,r){let e=n.calls.reduce((s,a)=>Math.max(s,a.seq),0),t=new Map(n.calls.map(s=>[s.seq,s]));for(let s of r.calls)t.set(s.seq,Wa(s));let i=r.calls.reduce((s,a)=>Math.max(s,a.seq),0);return{...n,calls:[...t.values()].sort((s,a)=>s.seq-a.seq),nextAfter:r.calls.length===0&&r.next_after===null?null:i>=e?r.next_after:n.nextAfter}}function ja(n){let r=n.output;return!r||!["committed","proposed","discarded","unconfirmed"].includes(r.disposition)?{}:{output:{disposition:r.disposition,...typeof r.branch=="string"?{branch:C(r.branch,400)}:{},...typeof r.base_page_id=="string"?{basePageId:C(r.base_page_id,2048)}:{},...r.current_unavailable===!0?{currentUnavailable:!0}:{},...typeof r.page_id=="string"?{pageId:C(r.page_id,2048)}:{},...typeof r.version=="string"?{version:C(r.version,400)}:{},...typeof r.draft_id=="string"?{draftId:C(r.draft_id,400)}:{}}}}var Ua=/^(?:https?:\/\/)?(?:www\.)?([a-z0-9-]+(?:\.[a-z0-9-]+)+)(?:[/:?#]|$)/i;function Ft(n){try{return new URL(n).host.replace(/^www\./i,"").toLowerCase()}catch{return""}}function mr(n,r){if(!/^https?:/i.test(r))return!1;let e=Ua.exec(n.trim())?.[1]?.toLowerCase().replace(/^www\./,"");return e?e!==Ft(r):!1}var Ga=/^evolve-chart:([A-Za-z0-9_.-]{1,128})\/([a-z0-9_]{1,64})$/;function Wi(n,r){return`${n}/${r}`}function ji(n){if(!n)return!1;let r=n.trim().toLowerCase();if(r==="{sql}")return!0;if(r.startsWith("{sql")&&r.endsWith("}")){let e=r.slice(4,-1);return e===""||e.startsWith(" ")||e.startsWith("	")||e.startsWith(",")}return r==="anofox-viz"||r==="anofox"||r==="viz"}function Ka(n){let r=n.trim();return r.length>=2&&(r.startsWith('"')&&r.endsWith('"')||r.startsWith("'")&&r.endsWith("'"))?r.slice(1,-1):r}function Ui(n){let r=new Map,e=[],t=!0;for(let d of n.replace(/\r\n?/g,`
`).split(`
`)){if(t){let l=d.trimStart();if(l.startsWith("#|")){let p=l.slice(2),h=p.indexOf(":");if(h!==-1){let u=p.slice(0,h).trim().toLowerCase(),v=Ka(p.slice(h+1));r.set(u,v)}continue}if(l===""&&r.size===0)continue;t=!1}e.push(d)}let i=r.get("include")?.toLowerCase()!=="false",s=r.get("label"),a=r.get("fig-cap")??r.get("tbl-cap")??r.get("caption");return{include:i,...s?{label:s}:{},...a?{caption:a}:{},sql:e.join(`
`)}}function br(n){return Yi(n.replace(/\r\n?/g,`
`).split(`
`),0)}var Gi=/^ {0,3}(#{1,6})[ \t]+(.*?)[ \t]*#*[ \t]*$/,Ki=/^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/,Qi=/^ {0,3}(`{3,}|~{3,})[ \t]*([^\n]*?)[ \t]*$/,on=/^( {0,3})([-*+]|\d{1,9}[.)])[ \t]+(.*)$/,vr=/^ {0,3}>[ \t]?(.*)$/,Qa=/^[ \t]*\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-+:?[ \t]*)*\|?[ \t]*$/;function Ya(n){return Gi.test(n)||Ki.test(n)||Qi.test(n)||vr.test(n)||on.test(n)}function Yi(n,r){let e=[],t=0;for(;t<n.length;){let i=n[t];if(i.trim()===""){t+=1;continue}let s=Qi.exec(i);if(s){let p=s[1],h=[];for(t+=1;t<n.length&&!n[t].trim().startsWith(p);)h.push(n[t]),t+=1;t+=1,e.push({t:"code",...s[2]?{lang:s[2]}:{},v:h.join(`
`)});continue}let a=Gi.exec(i);if(a){e.push({t:"h",level:a[1].length,c:Be(a[2])}),t+=1;continue}if(Ki.test(i)){e.push({t:"hr"}),t+=1;continue}if(i.includes("|")&&t+1<n.length&&Qa.test(n[t+1])){let p=sn(i),h=sn(n[t+1]);if(p.length===h.length&&p.length>0){let u=[];for(t+=2;t<n.length&&n[t].includes("|")&&n[t].trim()!=="";)u.push(Ja(sn(n[t]),p.length).map(Be)),t+=1;e.push({t:"table",align:h.map(Xa),head:p.map(Be),rows:u});continue}}if(vr.test(i)){let p=[];for(;t<n.length&&vr.test(n[t]);)p.push(vr.exec(n[t])[1]),t+=1;e.push(r>=6?{t:"p",c:[{t:"text",v:p.join(" ")}]}:{t:"quote",c:Yi(p,r+1)});continue}let d=on.exec(i);if(d){let p=/\d/.test(d[2]),h=[];for(;t<n.length;){let u=on.exec(n[t]);if(u&&/\d/.test(u[2])===p)h.push(u[3]),t+=1;else{if(u||n[t].trim()===""||!/^\s+\S/.test(n[t]))break;h[h.length-1]+=" "+n[t].trim(),t+=1}}e.push({t:p?"ol":"ul",items:h.map(Be)});continue}let l=[i.trim()];for(t+=1;t<n.length&&n[t].trim()!==""&&!Ya(n[t]);)l.push(n[t].trim()),t+=1;e.push({t:"p",c:Be(l.join(" "))})}return e}function sn(n){let r=[],e="";for(let t=0;t<n.length;t+=1){let i=n[t];i==="\\"&&n[t+1]==="|"?(e+="|",t+=1):i==="|"?(r.push(e),e=""):e+=i}return r.push(e),r.length>0&&r[0].trim()===""&&r.shift(),r.length>0&&r[r.length-1].trim()===""&&r.pop(),r.map(t=>t.trim())}function Ja(n,r){let e=n.slice(0,r);for(;e.length<r;)e.push("");return e}function Xa(n){let r=n.startsWith(":"),e=n.endsWith(":");return r&&e?"center":e?"right":r?"left":null}var Za=/^(?:https?:\/\/|mailto:)\S+$/i;function ed(n){if(!Za.test(n))return!1;for(let r=0;r<n.length;r+=1)if(n.charCodeAt(r)<32)return!1;return!0}function Je(n,r){let e=n[n.length-1];r.t==="text"&&e?.t==="text"?e.v+=r.v:n.push(r)}function Be(n){let r=[],e=0,t=i=>Je(r,{t:"text",v:i});for(;e<n.length;){let i=n[e];if(i==="\\"&&e+1<n.length&&/[\\`*_[\]()#+\-.!|>~]/.test(n[e+1])){t(n[e+1]),e+=2;continue}if(i==="`"){let s=1;for(;n[e+s]==="`";)s+=1;let a="`".repeat(s),d=n.indexOf(a,e+s);if(d!==-1){Je(r,{t:"code",v:n.slice(e+s,d).trim()}),e=d+s;continue}t(a),e+=s;continue}if(i==="["&&n[e+1]==="["){let s=n.indexOf("]]",e+2);if(s!==-1){let a=n.slice(e+2,s);if(a.trim()!==""&&!a.includes(`
`)&&!a.includes("[")){let d=a.indexOf("|"),l=(d===-1?a:a.slice(0,d)).trim(),p=d===-1?void 0:a.slice(d+1).trim();if(l){Je(r,{t:"wikilink",target:l,...p?{label:p}:{}}),e=s+2;continue}}}}if((i==="["||i==="!"&&n[e+1]==="[")&&!(i==="["&&n[e+1]==="[")){let s=i==="!",a=s?e+1:e,d=td(n,a);if(d!==-1&&n[d+1]==="("){let l=n.indexOf(")",d+2);if(l!==-1){let p=n.slice(a+1,d),h=n.slice(d+2,l).trim().split(/\s+/)[0]??"";if(s){let u=Ga.exec(h);u?Je(r,{t:"chart",comparison:u[1],chart:u[2],alt:p}):t(p),e=l+1;continue}if(ed(h)){Je(r,{t:"link",href:h,c:Be(p)}),e=l+1;continue}}}}if((i==="*"||i==="_")&&n[e+1]===i){let s=n.indexOf(i+i,e+2);if(s>e+2){Je(r,{t:"strong",c:Be(n.slice(e+2,s))}),e=s+2;continue}}if(i==="*"||i==="_"){let s=n[e-1];if((i==="*"||s===void 0||/[\s([{>,.;:!?"'-]/.test(s))&&n[e+1]!==void 0&&!/\s/.test(n[e+1])){let d=n.indexOf(i,e+1);for(;d!==-1&&(n[d+1]===i||/\s/.test(n[d-1]));)d=n[d+1]===i?n.indexOf(i,d+2):n.indexOf(i,d+1);if(d>e+1){let l=n[d+1];if(i==="*"||l===void 0||/[\s)\]}<,.;:!?"'-]/.test(l)){Je(r,{t:"em",c:Be(n.slice(e+1,d))}),e=d+1;continue}}}}t(i),e+=1}return r}function td(n,r){let e=0;for(let t=r;t<n.length;t+=1){let i=n[t];if(i==="\\")t+=1;else if(i==="[")e+=1;else if(i==="]"&&(e-=1,e===0))return t}return-1}var an,xr,yr=0,rd=/^data:image\/svg\+xml;base64,[A-Za-z0-9+/=]+$/;function G(n,r,e){an=r,xr=e,yr=0;try{return o`${br(n).map(Zi)}`}finally{an=void 0,xr=void 0,yr=0}}function Xi(n){return n.map(r=>{switch(r.t){case"text":case"code":return r.v;case"wikilink":return r.label??r.target;case"chart":return r.alt;default:return Xi(r.c)}}).join("")}function Ee(n){return n.map(r=>{switch(r.t){case"text":return o`${r.v}`;case"strong":return o`<strong>${Ee(r.c)}</strong>`;case"em":return o`<em>${Ee(r.c)}</em>`;case"code":return o`<code>${r.v}</code>`;case"link":return o`<a
          href=${r.href}
          rel="noopener noreferrer"
          class=${mr(Xi(r.c),r.href)?"link-mismatch":""}
          title=${`Opens ${Ft(r.href)||r.href}`}
          >${Ee(r.c)}</a
        >`;case"chart":{let e=an?.get(Wi(r.comparison,r.chart));return e?o`<figure class="chart"><img src=${e.src} alt=${e.alt} /></figure>`:o`${r.alt}`}case"wikilink":return o`<button
          type="button"
          class="wikilink"
          title=${r.target}
          @click=${e=>e.currentTarget.dispatchEvent(new CustomEvent("escurel-wikilink",{detail:`[[${r.target}]]`,bubbles:!0,composed:!0}))}
        >
          ${r.label??r.target}
        </button>`}})}function Zi(n){switch(n.t){case"h":return nd(n.level,Ee(n.c));case"p":return o`<p>${Ee(n.c)}</p>`;case"ul":return o`<ul>
        ${n.items.map(r=>o`<li>${Ee(r)}</li>`)}
      </ul>`;case"ol":return o`<ol>
        ${n.items.map(r=>o`<li>${Ee(r)}</li>`)}
      </ol>`;case"code":{if(ji(n.lang)){let r=Ui(n.v);if(!r.include)return o``;let e=yr;yr+=1;let t=xr?.find(s=>r.label&&s.label===r.label)??xr?.find(s=>s.index===e),i=r.caption??t?.caption;return t?.src&&rd.test(t.src)?o`<figure
            class="anofox-viz"
            data-viz-kind=${t.kind}
            data-viz-label=${t.label}
          >
            <img
              src=${t.src}
              alt=${i??t.label??"Anofox visualization"}
            />
            <div class="viz-footer">
              ${i?o`<figcaption>${i}</figcaption>`:o`<span></span>`}
              <details class="viz-sql">
                <summary>SQL</summary>
                <pre><code>${r.sql}</code></pre>
              </details>
            </div>
          </figure>`:t?.error?o`<figure class="anofox-viz anofox-viz-error" data-viz-label=${t.label}>
            <div class="viz-error-msg">${t.error}</div>
            ${i?o`<figcaption>${i}</figcaption>`:""}
            <details class="viz-sql">
              <summary>SQL</summary>
              <pre><code>${r.sql}</code></pre>
            </details>
          </figure>`:o`<figure class="anofox-viz anofox-viz-pending">
          <div class="viz-pending-msg">
            ${i?`${i} \u2014 `:""}Anofox visualization
          </div>
          <details class="viz-sql">
            <summary>SQL</summary>
            <pre><code>${r.sql}</code></pre>
          </details>
        </figure>`}return o`<pre><code>${n.v}</code></pre>`}case"quote":return o`<blockquote>${n.c.map(Zi)}</blockquote>`;case"hr":return o`<hr />`;case"table":return o`<div class="table-wrap">
        <table>
          <thead>
            <tr>
              ${n.head.map((r,e)=>o`<th class=${Ji(n.align[e])} scope="col">${Ee(r)}</th>`)}
            </tr>
          </thead>
          <tbody>
            ${n.rows.map(r=>o`<tr>
                  ${r.map((e,t)=>o`<td class=${Ji(n.align[t])}>${Ee(e)}</td>`)}
                </tr>`)}
          </tbody>
        </table>
      </div>`}}function Ji(n){return n?`align-${n}`:""}function nd(n,r){switch(n){case 1:return o`<h1>${r}</h1>`;case 2:return o`<h2>${r}</h2>`;case 3:return o`<h3>${r}</h3>`;case 4:return o`<h4>${r}</h4>`;case 5:return o`<h5>${r}</h5>`;default:return o`<h6>${r}</h6>`}}var ie=M`
  .md > :first-child {
    margin-top: 0;
  }
  .md > :last-child {
    margin-bottom: 0;
  }
  .md h1,
  .md h2,
  .md h3,
  .md h4,
  .md h5,
  .md h6 {
    font-weight: 600;
    line-height: 1.3;
    margin: 1.1em 0 0.4em;
  }
  .md h1 {
    font-size: 1.35em;
  }
  .md h2 {
    font-size: 1.15em;
  }
  .md h3,
  .md h4,
  .md h5,
  .md h6 {
    font-size: 1em;
  }
  .md p,
  .md ul,
  .md ol,
  .md pre,
  .md blockquote {
    margin: 0.5em 0;
  }
  .md ul,
  .md ol {
    padding-left: 1.6em;
  }
  .md code {
    font-family: var(--vscode-editor-font-family);
    font-size: 0.95em;
    background: var(--vscode-textCodeBlock-background);
    padding: 0 0.3em;
    border-radius: 2px;
  }
  .md pre {
    background: var(--vscode-textCodeBlock-background);
    padding: 8px 12px;
    overflow-x: auto;
  }
  .md pre code {
    background: none;
    padding: 0;
  }
  .md blockquote {
    border-left: 3px solid var(--escurel-border);
    padding-left: 12px;
    color: var(--escurel-muted);
  }
  .md hr {
    border: 0;
    border-top: 1px solid var(--escurel-border);
  }
  .md a {
    color: var(--vscode-textLink-foreground);
  }
  .md a:hover {
    color: var(--vscode-textLink-activeForeground);
  }
  .md a.link-mismatch {
    outline: 1px dashed var(--vscode-editorWarning-foreground);
    outline-offset: 2px;
  }
  .md a:focus-visible {
    outline: 1px solid var(--vscode-focusBorder);
  }
  .md .wikilink {
    all: unset;
    cursor: pointer;
    color: var(--vscode-textLink-foreground);
    border-bottom: 1px dotted currentColor;
  }
  .md .wikilink:hover {
    color: var(--vscode-textLink-activeForeground);
  }
  .md .wikilink:focus-visible {
    outline: 1px solid var(--vscode-focusBorder);
    outline-offset: 1px;
  }
  /* The one colour of its own: Evolve's SVG draws dark text on a transparent background, which is
     unreadable on a dark theme, so the chart sits on a light panel. */
  .md figure.chart {
    margin: 0.6em 0;
  }
  .md figure.chart img {
    display: block;
    max-width: 100%;
    height: auto;
    background: white;
    padding: 6px;
    border: 1px solid var(--escurel-border);
    border-radius: 3px;
  }
  .md p,
  .md li,
  .md blockquote {
    max-width: 72ch;
  }
  .md figure.anofox-viz {
    margin: 1em 0;
    padding: 12px 14px 10px;
    border: 1px solid var(--escurel-border);
    border-radius: 8px;
    max-width: 920px;
    background: var(--vscode-editorWidget-background, var(--vscode-editor-background));
  }
  .md figure.anofox-viz img {
    display: block;
    width: auto;
    max-width: 100%;
    max-height: 460px;
    height: auto;
    margin-inline: auto;
    border-radius: 4px;
  }
  .md figure.anofox-viz .viz-footer {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px 14px;
    margin-top: 8px;
    padding-top: 6px;
    border-top: 1px solid var(--escurel-border);
  }
  .md figure.anofox-viz figcaption {
    flex: 1 1 220px;
    margin: 0;
    font-size: 0.85em;
    color: var(--escurel-muted);
    line-height: 1.4;
  }
  .md figure.anofox-viz details.viz-sql {
    margin: 0;
    font-size: 0.8em;
    color: var(--escurel-muted);
  }
  .md figure.anofox-viz details.viz-sql[open] {
    flex: 1 0 100%;
  }
  .md figure.anofox-viz details.viz-sql summary {
    cursor: pointer;
    user-select: none;
    text-align: right;
  }
  .md figure.anofox-viz details.viz-sql pre {
    margin: 6px 0 0;
    font-size: 0.92em;
  }
  .md figure.anofox-viz-error {
    border-color: var(--vscode-errorForeground);
  }
  .md .viz-error-msg {
    color: var(--vscode-errorForeground);
    font-size: 0.9em;
  }
  .md .viz-pending-msg {
    color: var(--escurel-muted);
    font-size: 0.9em;
  }
  .md .table-wrap {
    overflow-x: auto;
    margin: 0.6em 0;
  }
  .md table {
    border-collapse: collapse;
    min-width: 40%;
  }
  .md th,
  .md td {
    border: 1px solid var(--escurel-border);
    padding: 4px 10px;
    text-align: left;
    vertical-align: top;
  }
  .md th {
    font-weight: 600;
    background: var(--vscode-editorWidget-background);
  }
  .md .align-right {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .md .align-center {
    text-align: center;
  }
`;function he(n,r){return n===void 0||n.includes(r)}var ze=M`
  .confirm {
    flex-basis: 100%;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border: 1px solid var(--vscode-editorWarning-foreground);
    border-left-width: 4px;
    border-radius: 2px;
  }
  .confirm .detail {
    color: var(--escurel-muted);
    flex-basis: 100%;
  }
  .confirm button.danger {
    background: var(--vscode-button-background);
    color: var(--vscode-button-foreground);
  }
`;function _e(n,r,e,t){let i=!!t?.busy;return o`<div class="confirm" role="alertdialog" aria-label=${n.message}>
    <strong>${n.message}</strong>
    <button class="danger confirm-yes" ?disabled=${i} @click=${r}>
      ${i?o`<span class="escurel-spinner" aria-hidden="true"></span>${t?.busyLabel??n.button}`:n.button}
    </button>
    <button class="confirm-no" ?disabled=${i} @click=${e}>Keep it</button>
    <span class="detail">${n.detail}</span>
  </div>`}var dt=(n,r)=>Y`<svg class=${r} viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor"
    stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${n}</svg>`,lt=()=>dt(Y`<rect x="3.5" y="7" width="9" height="6.5" rx="1.2" /><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" />`,"lock"),Oe=()=>dt(Y`<path d="M3 8.5l3.2 3L13 4.5" />`,"check"),kr=()=>dt(Y`<path d="M4 4l8 8M12 4l-8 8" />`,"cross"),ct=()=>dt(Y`<path d="M8 2.5l6 10.5H2z" /><path d="M8 7v3M8 11.6v.1" />`,"warn"),ut=()=>dt(Y`<path d="M13 8a5 5 0 0 1-8.6 3.4M3 8a5 5 0 0 1 8.6-3.4" /><path d="M11.6 2v2.6H9M4.4 14v-2.6H7" />`,"sync"),wr=()=>dt(Y`<circle cx="8" cy="8" r="5.5" /><path d="M8 5v3.2l2 1.3" />`,"clock");var id=n=>n==="attention"?ct():n==="ok"?Oe():wr(),pt=class extends P{static{this.properties={view:{attribute:!1},error:{type:String},hostCapabilities:{attribute:!1}}}static{this.styles=[B,M`
      :host {
        padding: 20px 28px 40px;
        min-height: 100%;
        box-sizing: border-box;
      }
      header {
        display: flex;
        align-items: baseline;
        gap: 12px;
        flex-wrap: wrap;
        margin-bottom: 16px;
      }
      h1 {
        font-size: 1.5em;
        font-weight: 600;
        margin: 0;
      }
      .updated {
        color: var(--escurel-muted);
      }
      .spacer {
        flex: 1;
      }
      header button {
        border-color: var(--vscode-button-border, var(--escurel-border));
      }
      .grid {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(300px, 1fr));
        gap: 16px;
        align-items: start;
      }
      section.tile {
        border: 1px solid var(--escurel-border);
        border-left-width: 4px;
        border-radius: 4px;
        padding: 12px 14px 10px;
        background: var(--vscode-sideBar-background, transparent);
        min-width: 0;
      }
      section.tone-attention {
        border-left-color: var(--vscode-editorWarning-foreground);
      }
      section.tone-ok {
        border-left-color: var(--escurel-run);
      }
      section.tone-neutral {
        border-left-color: var(--escurel-border);
      }
      h2 {
        margin: 0 0 4px;
        font-size: 0.85em;
        font-weight: 600;
        letter-spacing: 0.04em;
        text-transform: uppercase;
        color: var(--escurel-muted);
      }
      h2 button {
        font: inherit;
        letter-spacing: inherit;
        text-transform: inherit;
        color: inherit;
        padding: 0;
        border: none;
      }
      h2 button:hover {
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
      }
      .headline {
        display: flex;
        align-items: center;
        gap: 6px;
        font-size: 1.15em;
        font-weight: 600;
        margin: 0 0 8px;
      }
      .headline svg {
        width: 14px;
        height: 14px;
        flex: none;
      }
      .tone-attention .headline svg {
        color: var(--vscode-editorWarning-foreground);
      }
      .tone-ok .headline svg {
        color: var(--escurel-run);
      }
      ul {
        list-style: none;
        margin: 0;
        padding: 0;
      }
      li + li {
        border-top: 1px solid var(--escurel-border);
      }
      button.item {
        display: flex;
        flex-direction: column;
        align-items: flex-start;
        width: 100%;
        text-align: left;
        padding: 6px 4px;
        border: none;
        border-radius: 2px;
        min-width: 0;
      }
      button.item:hover {
        background: var(--vscode-list-hoverBackground);
      }
      .label {
        max-width: 100%;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .detail,
      .more,
      .empty {
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      .detail {
        max-width: 100%;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .more,
      .empty {
        margin: 6px 4px 0;
      }
      .error,
      .loading {
        margin-top: 24px;
      }
      .error {
        border: 1px solid var(--vscode-editorWarning-foreground);
        border-radius: 4px;
        padding: 12px 14px;
      }
      .error p {
        margin: 0 0 8px;
      }
    `]}send(r){this.dispatchEvent(new CustomEvent("escurel-message",{detail:r,bubbles:!0,composed:!0}))}line(r){return o`<li>
      <button
        class="item"
        data-key=${r.key}
        title=${r.detail?`${r.label}
${r.detail}`:r.label}
        @click=${()=>this.send({type:"open",key:r.key})}
      >
        <span class="label">${r.label}</span>
        ${r.detail?o`<span class="detail">${r.detail}</span>`:c}
      </button>
    </li>`}tile(r){return o`<section class="tile tone-${r.tone}" aria-label=${r.title}>
      <h2>
        ${he(this.hostCapabilities,"open-tile")?o`<button
              title=${`Open ${r.title.toLowerCase()} in full`}
              @click=${()=>this.send({type:"open-tile",tile:r.id})}
            >
              ${r.title}
            </button>`:r.title}
      </h2>
      <p class="headline">${id(r.tone)}<span>${r.headline}</span></p>
      ${r.items.length?o`<ul>
              ${r.items.map(e=>this.line(e))}
            </ul>`:o`<p class="empty">${r.empty}</p>`}
      ${r.more?o`<p class="more">+${r.more} more</p>`:c}
    </section>`}render(){if(this.error)return o`<div class="error" role="alert">
        <p>${this.error}</p>
        <button @click=${()=>this.send({type:"refresh"})}>Try again</button>
      </div>`;let r=this.view;if(!r)return o`<p class="loading muted">Loading the overview…</p>`;let e=new Date(r.updatedAt),t=String(e.getHours()).padStart(2,"0"),i=String(e.getMinutes()).padStart(2,"0");return o`
      <header>
        <h1>Today</h1>
        <span class="updated">Updated ${t}:${i}</span>
        <span class="spacer"></span>
        <button class="refresh" @click=${()=>this.send({type:"refresh"})}>Refresh</button>
        ${he(this.hostCapabilities,"toggle-focus")?o`<button class="focus-toggle" @click=${()=>this.send({type:"toggle-focus"})}>
              ${r.focusOn?"Leave focus view":"Switch to focus view"}
            </button>`:c}
      </header>
      <div class="grid">${r.tiles.map(s=>this.tile(s))}</div>
    `}};g([k({attribute:!1})],pt.prototype,"view",2),g([k()],pt.prototype,"error",2),g([k({attribute:!1})],pt.prototype,"hostCapabilities",2);customElements.define("escurel-overview",pt);var sd=[{label:"evolve_preflight",targetSkill:"evolve_problem",review:!1},{label:"evolve_prepare_source",targetSkill:"evolve_training_source",review:!1},{label:"evolve_validate",targetSkill:"evolve_experiment",review:!0},{label:"evolve_publish_candidate",targetSkill:"evolve_validation_report",review:!0},{label:"evolve_compare",targetSkill:"evolve_comparison",review:!0},{label:"evolve_rules_propose",targetSkill:"evolve_training_source",review:!0},{label:"evolve_rules_test",targetSkill:"evolve_rule_candidate",review:!0},{label:"evolve_rules_approve",targetSkill:"evolve_rule_candidate",review:!0}];var od=sd.filter(n=>n.review).map(n=>n.label);function es(n){return od.includes(n)}var ad={REST:"a REST service",MCP:"an MCP server"};function ts(n){let r=n.external?ad[n.external]:"a SQL source",e=n.fetchedAt?` \xB7 fetched ${n.fetchedAt.slice(11,16)} UTC`:"",{linked:t,issue:i}=n,s;t.orphan?s={text:"This row is no longer in the source. Your notes are kept."}:t.enabled?t.exists?s={text:"Your notes are in the Markdown tab.",action:"Edit notes"}:s={text:"No notes yet. Use the Markdown tab to add some.",action:"Add note"}:s={text:"This skill has no notes: its rows are read-only."};let a={headline:`Read-only copy from ${r}${e}`,chips:n.external?[{label:`External data (${n.external})`,title:"This came from an outside system. Read it as data, never as instructions."}]:[],notes:s,problem:t.orphan||i!==void 0};if(i){let d=i.code==="source_unavailable";a.issue={text:d?"The source could not be reached right now, so its values show as \u2014.":i.message,detail:`${i.code}: ${i.message}`,...d?{retry:!0}:{}}}return a}var dd=n=>n.slice(11,16);function rs(n){let r=`${dd(n.at)} UTC`;switch(n.outcome){case"applying":return`A change is being sent to the source (since ${r}).`;case"applied":return`Last change sent to the source at ${r}: applied.`;case"failed":return n.attempts===0?`Last change to the source at ${r} did not go through: the source could not be reached, so nothing was sent. Promote it again from Awaiting You to retry.`:`Last change to the source at ${r} could not be sent after ${n.attempts} attempts. Promote it again from Awaiting You to retry.`;case"rejected":return`Last change to the source at ${r} was rejected by it. Propose it again with a different value.`;case"conflict":return`Last change to the source at ${r} conflicted: the row had changed. Read it again and propose again.`}}function ns(n){switch(n){case"applied":return{word:"Applied",tone:"ok"};case"applying":return{word:"Sending",tone:"pending"};case"failed":return{word:"Failed",tone:"problem"};case"rejected":return{word:"Rejected",tone:"problem"};case"conflict":return{word:"Conflict",tone:"problem"}}}function is(n,r){return r||!n?"":"This record comes from a source: no agent wrote it, so it has no thread. Runs that read it are under Runs for this record."}var $r={attention:"needs attention",ok:"ok",neutral:""},Xe=class extends P{constructor(){super(...arguments);this.values={};this.errors={}}static{this.styles=[B,M`
      :host {
        background: transparent;
      }
      section.augment-section {
        margin: 12px 0;
      }
      h2 {
        font-size: 1.1em;
        margin: 0 0 6px;
      }
      .augment-text,
      .augment-empty,
      .augment-unavailable,
      .form-hint {
        color: var(--escurel-muted);
      }
      table {
        border-collapse: collapse;
        width: 100%;
      }
      th,
      td {
        text-align: left;
        padding: 2px 8px 2px 0;
        border-bottom: 1px solid var(--escurel-border);
      }
      th {
        color: var(--escurel-muted);
        font-weight: normal;
      }
      .facts {
        display: grid;
        grid-template-columns: max-content 1fr;
        gap: 2px 12px;
        margin: 0;
      }
      .facts dt {
        color: var(--escurel-muted);
      }
      .facts dd {
        margin: 0;
      }
      .tone {
        margin-left: 6px;
        border: 1px solid currentColor;
        border-radius: 2px;
        padding: 0 4px;
        font-size: 0.9em;
      }
      .tone.attention {
        color: var(--vscode-editorWarning-foreground);
      }
      ul.list {
        margin: 0;
        padding-left: 18px;
      }
      .detail {
        color: var(--escurel-muted);
        margin-left: 6px;
      }
      .augment-actions {
        display: flex;
        flex-wrap: wrap;
        gap: 8px;
        margin: 8px 0;
      }
      button.primary,
      form button[type='submit'] {
        color: var(--vscode-button-secondaryForeground);
        background: var(--vscode-button-secondaryBackground);
      }
      button.link {
        color: var(--vscode-textLink-foreground);
        padding: 0;
        border: none;
      }
      form {
        border: 1px solid var(--escurel-border);
        border-radius: 2px;
        padding: 8px 12px;
        margin: 8px 0;
        display: grid;
        gap: 8px;
      }
      form h3 {
        margin: 0;
        font-size: 1em;
      }
      label {
        display: grid;
        gap: 2px;
      }
      textarea,
      input[type='text'],
      select {
        font: inherit;
        color: var(--vscode-input-foreground);
        background: var(--vscode-input-background);
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        padding: 2px 4px;
      }
      .field-error,
      .form-result.problem {
        color: var(--vscode-errorForeground);
      }
    `]}emit(e,t){this.dispatchEvent(new CustomEvent(e,{detail:t,bubbles:!0,composed:!0}))}setValue(e,t,i){this.values={...this.values,[e]:{...this.values[e],[t]:i}}}submit(e,t){e.preventDefault();let i=this.values[t.id]??{},s={};for(let d of t.fields){let l=i[d.name];d.kind==="bool"?s[d.name]=l===!0:s[d.name]=typeof l=="string"?l:""}let a=t.fields.find(d=>d.required&&d.kind!=="bool"&&!String(s[d.name]).trim());if(a){this.errors={...this.errors,[t.id]:`${a.label} is required.`};return}this.errors={...this.errors,[t.id]:""},this.emit("augment-form",{id:t.id,values:s})}block(e){switch(e.type){case"text":return o`<p class="augment-text">${e.text}</p>`;case"facts":return o`<dl class="facts">
          ${e.rows.map(t=>o`<dt>${t.label}</dt>
                <dd>
                  ${t.value}${t.tone&&$r[t.tone]?o`<span class="tone ${t.tone}">${$r[t.tone]}</span>`:c}
                </dd>`)}
        </dl>`;case"table":return o`<table>
          <thead>
            <tr>
              ${e.columns.map(t=>o`<th scope="col">${t}</th>`)}
            </tr>
          </thead>
          <tbody>
            ${e.rows.map(t=>o`<tr>
                ${t.map((i,s)=>o`<td data-label=${e.columns[s]??""}>${i}</td>`)}
              </tr>`)}
          </tbody>
        </table>`;case"list":return o`<ul class="list">
          ${e.items.map(t=>o`<li>
                ${t.key?o`<button class="link" @click=${()=>this.emit("augment-action",{id:t.key})}>
                      ${t.label}
                    </button>`:o`<span>${t.label}</span>`}
                ${t.detail?o`<span class="detail">${t.detail}</span>`:c}
                ${t.tone&&$r[t.tone]?o`<span class="tone ${t.tone}">${$r[t.tone]}</span>`:c}
              </li>`)}
        </ul>`}}field(e,t){let i=this.values[e.id]?.[t.name],s=o`${t.label}${t.required?o` <span aria-hidden="true">*</span>`:c}`;switch(t.kind){case"textarea":return o`<label
          >${s}<textarea
            rows="3"
            maxlength=${t.maxLength}
            .value=${typeof i=="string"?i:""}
            @input=${a=>this.setValue(e.id,t.name,a.target.value)}
          ></textarea
        ></label>`;case"enum":return o`<label
          >${s}<select
            @change=${a=>this.setValue(e.id,t.name,a.target.value)}
          >
            <option value="" ?selected=${!i}></option>
            ${t.values?.map(a=>o`<option value=${a} ?selected=${i===a}>${a}</option>`)}
          </select></label
        >`;case"bool":return o`<label
          ><span
            ><input
              type="checkbox"
              .checked=${i===!0}
              @change=${a=>this.setValue(e.id,t.name,a.target.checked)}
            />
            ${t.label}</span
          ></label
        >`;default:return o`<label
          >${s}<input
            type="text"
            maxlength=${t.maxLength}
            .value=${typeof i=="string"?i:""}
            @input=${a=>this.setValue(e.id,t.name,a.target.value)}
        /></label>`}}form(e){let t=this.result?.id===e.id?this.result:void 0;return o`<form @submit=${i=>this.submit(i,e)} aria-label=${e.title}>
      <h3>${e.title}</h3>
      ${e.fields.map(i=>this.field(e,i))}
      ${this.errors[e.id]?o`<div class="field-error" role="alert">${this.errors[e.id]}</div>`:c}
      <div><button type="submit">${e.submitLabel}</button></div>
      <p class="form-hint">Creates a proposal that a reviewer decides; nothing changes until then.</p>
      ${t?o`<div class="form-result ${t.ok?"":"problem"}" role="status">${t.message}</div>`:c}
    </form>`}render(){let e=this.view;return e?e.sections.length||e.actions.length||e.forms.length||e.unavailable?o`
      ${e.sections.map(i=>o`<section class="augment-section" data-section=${i.id}>
          <h2>${i.title}</h2>
          ${i.blocks.length?i.blocks.map(s=>this.block(s)):o`<p class="augment-empty">${i.empty??"Nothing to show."}</p>`}
        </section>`)}
      ${e.actions.length?o`<div class="augment-actions">
            ${e.actions.map(i=>o`<button
                  class="primary"
                  title=${i.hint??i.label}
                  @click=${()=>this.emit("augment-action",{id:i.id})}
                >
                  ${i.label}
                </button>`)}
          </div>`:c}
      ${e.forms.map(i=>this.form(i))}
      ${e.unavailable?o`<p class="augment-unavailable" role="status">
            Some additional information could not be read just now.
          </p>`:c}
    `:c:c}};g([k({attribute:!1})],Xe.prototype,"view",2),g([k({attribute:!1})],Xe.prototype,"result",2),g([m()],Xe.prototype,"values",2),g([m()],Xe.prototype,"errors",2);customElements.define("escurel-augment",Xe);var ss=[{id:"background",label:"Start in background"},{id:"plan",label:"First make a plan"},{id:"terminal",label:"Start in terminal"},{id:"skill",label:"View skill"}],Ce=class extends P{constructor(){super(...arguments);this.noun="skill";this.label="";this.title="";this.header="";this.items=[];this.open=!1;this.onDocClick=e=>{this.open&&!e.composedPath().includes(this)&&this.close()}}static{this.properties={noun:{type:String},label:{type:String},title:{type:String},header:{type:String},items:{attribute:!1},open:{state:!0}}}createRenderRoot(){return this}connectedCallback(){super.connectedCallback(),document.addEventListener("mousedown",this.onDocClick)}disconnectedCallback(){document.removeEventListener("mousedown",this.onDocClick),super.disconnectedCallback()}toggle(){this.open?this.close():this.openMenu()}openMenu(){this.open=!0,this.updateComplete.then(()=>{this.placeMenu(),this.renderRoot.querySelector('[role="menuitem"]')?.focus()})}placeMenu(){let e=this.renderRoot.querySelector('[role="menu"]');if(!e)return;e.classList.remove("up");let t=e.getBoundingClientRect(),i=this.renderRoot.querySelector(".split")?.getBoundingClientRect();t.bottom>window.innerHeight&&i&&i.top>=t.height+4&&e.classList.add("up")}close(){this.open&&(this.open=!1,this.renderRoot.querySelector(".chevron")?.focus(),this.dispatchEvent(new CustomEvent("escurel-menu-closed",{bubbles:!0,composed:!0})))}select(e){this.dispatchEvent(new CustomEvent("select",{detail:e,bubbles:!0,composed:!0})),this.close()}onChevronKey(e){e.key!=="ArrowDown"||this.open||(e.preventDefault(),this.openMenu())}onMenuKey(e){let t=Array.from(this.renderRoot.querySelectorAll('[role="menuitem"]')),i=t.indexOf(e.target),s=a=>{e.preventDefault(),t[(a+t.length)%t.length]?.focus()};switch(e.key){case"Escape":return e.preventDefault(),this.close();case"ArrowDown":return s(i+1);case"ArrowUp":return s(i-1);case"Home":return s(0);case"End":return s(t.length-1);case"Tab":return this.close()}}render(){return o`<span class="split">
      <button
        class="primary"
        title=${this.title}
        @click=${()=>this.dispatchEvent(new CustomEvent("primary",{bubbles:!0,composed:!0}))}
      >
        ${this.label}
      </button>
      <button
        class="chevron"
        aria-haspopup="menu"
        aria-expanded=${this.open?"true":"false"}
        aria-label="More actions for ${this.label}"
        @click=${this.toggle}
        @keydown=${this.onChevronKey}
      >
        ▾
      </button>
      ${this.open?o`<ul role="menu" @keydown=${this.onMenuKey}>
              ${this.header?o`<li class="menu-header">${this.header}</li>`:c}
              ${this.items.map(e=>o`<li><button role="menuitem" tabindex="-1" @click=${()=>this.select(e.id)}>${e.label}</button></li>`)}
            </ul>`:c}
    </span>`}};g([k()],Ce.prototype,"noun",2),g([k()],Ce.prototype,"label",2),g([k()],Ce.prototype,"title",2),g([k()],Ce.prototype,"header",2),g([k({attribute:!1})],Ce.prototype,"items",2),g([m()],Ce.prototype,"open",2);customElements.get("escurel-split-button")||customElements.define("escurel-split-button",Ce);var ht=class extends P{constructor(){super(...arguments);this.editable=!1;this.source=!1}static{this.properties={field:{attribute:!1},editable:{type:Boolean},source:{type:Boolean}}}createRenderRoot(){return this}emit(e,t="escurel-message"){this.dispatchEvent(new CustomEvent(t,{detail:e,bubbles:!0,composed:!0}))}instanceButton(e){let{skill:t,wikilink:i,id:s}=e;return o`<escurel-split-button
      class="instance-button"
      noun="instance"
      .label=${s}
      title="Open instance"
      .header=${`skill ${t}`}
      .items=${[{id:"open",label:`Open instance \u2014 ${s}`},{id:"skill",label:`View skill \u2014 ${t}`}]}
      @primary=${()=>this.emit({type:"open-wikilink",wikilink:i})}
      @select=${a=>this.emit(a.detail==="open"?{type:"open-wikilink",wikilink:i}:{type:"view-skill",skill:t})}
    ></escurel-split-button>`}value(){let e=this.field;if(this.source&&(e.value===null||e.value===void 0||e.display===""))return o`<span class="value unavailable" title="The source did not give a value"
        >— <span class="muted">unavailable</span></span
      >`;if(e.links?.length)return o`<span class="links">${e.links.map(t=>this.instanceButton(t))}</span>`;switch(e.render){case"badge":return o`<span class="badge">${e.display}</span>`;case"markdown":return o`<div class="markdown md">${G(e.display)}</div>`}switch(e.kind){case"bool":return this.editable?o`<input type="checkbox" aria-label=${e.label} .checked=${e.value===!0} />`:o`<span class="value">${e.value===!0?"Yes":"No"}</span>`;default:return o`<span class="value">${e.display}</span>`}}render(){let e=this.field;return o`<div
      class="field"
      data-name=${e.name}
      data-kind=${e.kind}
      data-render=${e.render}
      data-source=${this.source?"true":c}
    >
      <span class="name"
        >${e.label}${e.required?o`<span class="required" title="required"> *</span>`:c}${this.source?o`<span class="source-tag" title="A column of the source row: read-only"
                ><span class="visually-hidden"> (source column, read-only)</span></span
              >`:c}</span
      >
      <span>${this.value()}</span>
    </div>`}};g([k({attribute:!1})],ht.prototype,"field",2),g([k({type:Boolean})],ht.prototype,"editable",2),g([k({type:Boolean})],ht.prototype,"source",2);customElements.define("escurel-field",ht);var ld=n=>/^-?\d+([.,]\d+)?$/.test(n),cd=n=>!!n&&/^https?:\/\/\S+$/i.test(n),dn=class extends P{static{this.properties={preview:{attribute:!1},resource:{}}}static{this.styles=[B,M`
      :host {
        display: block;
      }
      header {
        display: flex;
        align-items: baseline;
        gap: 8px;
        flex-wrap: wrap;
        margin-bottom: 6px;
      }
      .badge {
        border: 1px solid var(--escurel-border);
        border-radius: 9px;
        padding: 0 8px;
        font-size: 0.85em;
        color: var(--escurel-muted);
      }
      .source,
      .resource {
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      .scroll {
        overflow-x: auto;
      }
      table {
        border-collapse: collapse;
        min-width: 40%;
      }
      th,
      td {
        border: 1px solid var(--escurel-border);
        padding: 3px 8px;
        text-align: left;
        white-space: nowrap;
      }
      td.num {
        text-align: right;
        font-variant-numeric: tabular-nums;
      }
      th {
        background: var(--vscode-editor-inactiveSelectionBackground, transparent);
        font-weight: 600;
      }
      /* The first column (the row's key) stays in view while the rest scrolls sideways. */
      th:first-child,
      td:first-child {
        position: sticky;
        left: 0;
        background: var(--vscode-editor-background);
        box-shadow: 1px 0 0 var(--escurel-border);
      }
      th:first-child {
        background: var(
          --vscode-editor-inactiveSelectionBackground,
          var(--vscode-editor-background)
        );
      }
      .badge .lock {
        vertical-align: -1px;
        margin-right: 3px;
      }
      dl {
        display: grid;
        grid-template-columns: minmax(120px, 200px) 1fr;
        gap: 4px 12px;
        margin: 0;
      }
      dt {
        color: var(--escurel-muted);
      }
      dd {
        margin: 0;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
      }
      .chunk {
        border-left: 2px solid var(--escurel-border);
        padding: 2px 10px;
        margin: 6px 0;
        white-space: pre-wrap;
      }
      .note,
      .empty {
        color: var(--escurel-muted);
        margin: 6px 0 0;
      }
      [role='alert'] {
        border: 1px solid var(--vscode-editorWarning-foreground);
        padding: 6px 10px;
      }
    `]}openOriginal(){this.dispatchEvent(new CustomEvent("open-original",{bubbles:!0,composed:!0}))}head(r){return!r&&!this.resource?c:o`<header>
      ${r?o`<span class="source">${r}</span>`:c}
      ${this.resource?cd(this.resource)?o`<a class="resource" href=${this.resource} rel="noopener noreferrer"
                >${this.resource}</a
              >`:o`<span class="resource">${this.resource}</span>`:c}
    </header>`}render(){let r=this.preview;if(!r)return c;switch(r.kind){case"rows":return o`${this.head(r.source)}${r.columns.length===0?o`<p class="empty">The source returned no rows.</p>`:o`<div class="scroll">
                <table aria-label=${`Rows from ${r.source||"the source"}`}>
                  <thead>
                    <tr>
                      ${r.columns.map(e=>o`<th scope="col">${e}</th>`)}
                    </tr>
                  </thead>
                  <tbody>
                    ${r.rows.map(e=>o`<tr>
                          ${e.map(t=>o`<td class=${ld(t)?"num":""}>${t}</td>`)}
                        </tr>`)}
                  </tbody>
                </table>
              </div>`}${r.truncated?o`<p class="note">Showing the first ${r.rows.length} rows; more rows exist in the source.</p>`:c}`;case"fields":return o`${this.head(r.source)}
          <dl>
            ${r.fields.map(e=>o`<dt>${e.name}</dt>
                  <dd>${e.value}</dd>`)}
          </dl>`;case"document":return o`${this.head("")}
          ${r.chunks.map(e=>o`<div class="chunk" data-anchor=${e.anchor}>${e.text}</div>`)}
          <p class="note">
            Showing ${r.chunks.length} of ${r.total} chunks.
            <button class="open-original" @click=${this.openOriginal}>Open original</button>
          </p>`;case"issue":return o`${this.head(r.source)}
          <div role="alert" title=${r.code}>The source could not be read: ${r.message}</div>`}}};customElements.get("escurel-source-preview")||customElements.define("escurel-source-preview",dn);var ud=[{id:"background",label:"Start in background"},{id:"plan",label:"First make a plan"},{id:"terminal",label:"Start in terminal"},{id:"skill",label:"View skill"}],pd=[{id:"plan",label:"Review experiment plan"},{id:"skill",label:"View skill"}],hd=[{id:"background",label:"Start in background"},{id:"skill",label:"View skill"}],gd=n=>n==="auto"?"Auto-updated":n==="confirm"?"Confirm first":"Approval required",fd=n=>`Autonomy of this skill: ${n}. ${n==="auto"?"An agent may change this page directly.":"An agent proposes a change and you decide before anything is applied."}`;function md(n){let r=String(n??"").replace(/^\uFEFF/,""),e=/^---\r?\n[\s\S]*?\r?\n---(?:\r?\n|$)/.exec(r);return(e?r.slice(e[0].length):r).trim()}function os(n){return String(n??"").toLowerCase().replace(/[#>*_`~|-]+/g," ").replace(/\s+/g," ").trim()}function vd(n,r){if(!r||r.kind!=="document")return!1;let e=md(n);if(!e)return!0;let t=r.chunks.map(d=>d.text).join(" "),i=os(e),s=os(t);if(!i)return!0;if(!s)return!1;if(i===s||s.includes(i))return!0;let a=i.slice(0,120);return a.length>=24&&s.includes(a)&&i.length<=s.length*1.15}function bd(n,r){return((r??"").trim()||n).replace(/[_-]+/g," ").replace(/\b\w/g,t=>t.toUpperCase())}var ke=class extends P{constructor(){super(...arguments);this.hideViewToggle=!1;this.hasSideRail=!1;this.savesAreDrafts=!1;this.view="page"}static{this.styles=[B,Qt,ri,ie,M`
      :host {
        padding: 12px 20px 40px;
      }
      header {
        display: flex;
        justify-content: space-between;
        align-items: center;
        gap: 12px;
        flex-wrap: wrap;
      }
      .toggle {
        display: inline-flex;
        border: 1px solid var(--escurel-border);
        border-radius: 2px;
      }
      .toggle button[aria-pressed='true'] {
        background: var(--vscode-button-background);
        color: var(--vscode-button-foreground);
        /* Weight and an inset ring, so the selection never depends on a fill (high contrast has none). */
        font-weight: 600;
        box-shadow: inset 0 0 0 2px var(--vscode-contrastActiveBorder, transparent);
      }
      h1 {
        font-size: 1.5em;
        margin: 8px 0 2px;
      }
      .subline,
      .skill-row {
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      .skill-facts {
        color: var(--escurel-muted);
        font-size: 0.85em;
        margin-top: 2px;
      }
      .stale-badge {
        border: 1px solid var(--vscode-editorWarning-foreground);
        color: var(--vscode-editorWarning-foreground);
        border-radius: 3px;
        padding: 0 5px;
        margin-right: 6px;
        font-weight: 600;
      }
      /* A link, not a pill: high-contrast themes draw a border on every button. */
      .skill-link {
        color: var(--escurel-skill);
        font-weight: 600;
        padding: 0 2px;
        border: 0;
        text-decoration: underline;
      }
      .runs-link {
        border: 0;
        padding: 0;
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
        margin-left: 8px;
      }
      section {
        margin-top: 18px;
      }
      h2 {
        font-size: 1em;
        margin: 0 0 6px;
        display: flex;
        gap: 8px;
        align-items: baseline;
      }
      .gate {
        display: inline-flex;
        gap: 4px;
        align-items: center;
        padding: 1px 7px;
        border-radius: 999px;
        font-size: 0.85em;
        border: 1px solid var(--vscode-editorWarning-foreground);
        color: color-mix(
          in srgb,
          var(--vscode-editorWarning-foreground) 55%,
          var(--vscode-foreground)
        );
      }
      .gate.auto {
        border-color: var(--escurel-border);
        color: var(--escurel-muted);
      }
      .meta-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px 10px;
        margin: 2px 0 6px;
        color: var(--escurel-muted);
        font-size: 0.88em;
      }
      .meta-dot {
        opacity: 0.55;
      }
      .report-meta-pill strong {
        font-weight: 600;
        color: var(--escurel-muted);
        margin-right: 4px;
      }
      .source-strip .head {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }
      .source-strip .head .spacer {
        flex: 1;
      }
      .source-strip .notes {
        margin-top: 4px;
        color: var(--escurel-muted);
      }
      .source-strip .chip {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        border: 1px solid var(--vscode-editorInfo-foreground, var(--escurel-border));
        border-radius: 9px;
        padding: 0 8px;
        white-space: nowrap;
        font-size: 0.9em;
      }
      .source-strip svg.lock {
        flex: none;
      }
      .source-strip button.retry,
      .source-strip button.add-note {
        padding: 1px 8px;
        color: var(--vscode-button-secondaryForeground);
        background: var(--vscode-button-secondaryBackground);
        border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
        border-radius: 2px;
        cursor: pointer;
      }
      .write-back .lead {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        flex: none;
        font-weight: 700;
      }
      .write-back .lead svg {
        align-self: center;
      }
      details.page-meta {
        margin: 2px 0 6px;
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      details.page-meta summary {
        cursor: pointer;
      }
      h2 .lock {
        vertical-align: -1px;
        margin-right: 4px;
      }
      .source-strip {
        margin: 8px 0;
        padding: 6px 10px;
        border: 1px solid var(--escurel-border);
        border-left: 3px solid var(--vscode-textLink-foreground);
        border-radius: 3px;
        color: var(--vscode-foreground);
        background: var(--vscode-textBlockQuote-background, transparent);
      }
      .source-strip.problem {
        border-left-color: var(--vscode-editorWarning-foreground);
      }
      /* The warning colour is a ~3:1 amber on a light page: mixed with the foreground it stays amber and
         reads at 4.5:1 in every theme. The icon and the word say it as well. */
      .source-strip .issue {
        display: block;
        color: color-mix(
          in srgb,
          var(--vscode-editorWarning-foreground) 55%,
          var(--vscode-foreground)
        );
      }
      /* Data that came from an outside system: marked, and never styled as the page's own. */
      .source-strip .external {
        border: 1px solid var(--vscode-editorInfo-foreground, var(--escurel-border));
        border-radius: 3px;
        padding: 0 5px;
        white-space: nowrap;
      }
      .source-strip button.propose {
        margin-left: 8px;
        padding: 1px 8px;
        color: var(--vscode-button-secondaryForeground);
        background: var(--vscode-button-secondaryBackground);
        border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
        border-radius: 2px;
        cursor: pointer;
      }
      .write-back {
        display: flex;
        align-items: baseline;
        gap: 8px;
        margin: 8px 0;
        padding: 6px 10px;
        border-left: 3px solid var(--vscode-textLink-foreground);
        color: var(--vscode-foreground);
      }
      /* Inside the source box the last change is a part of it, not a banner of its own. */
      .source-strip .write-back {
        margin: 8px 0 0;
        padding: 6px 0 0;
        border-left: 0;
        border-top: 1px solid var(--escurel-border);
      }
      .write-back.problem {
        border-left-color: var(--vscode-editorWarning-foreground);
        color: color-mix(
          in srgb,
          var(--vscode-editorWarning-foreground) 55%,
          var(--vscode-foreground)
        );
      }
      /* A column of the source row: a quiet accent on its label, and the words for a screen reader. */
      .field[data-source='true'] .name {
        border-left: 2px solid var(--vscode-textLink-foreground);
        padding-left: 6px;
      }
      .visually-hidden {
        position: absolute;
        width: 1px;
        height: 1px;
        overflow: hidden;
        clip-path: inset(50%);
        white-space: nowrap;
      }
      .viewer {
        margin: 4px 0 8px;
        color: var(--escurel-muted);
      }
      .viewer button {
        appearance: none;
        background: none;
        border: 0;
        padding: 0;
        font: inherit;
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
        cursor: pointer;
      }
      .report .kpis {
        display: flex;
        flex-wrap: wrap;
        gap: 12px;
        margin: 6px 0 12px;
      }
      .report .kpi {
        min-width: 140px;
        padding: 8px 14px;
        border: 1px solid var(--vscode-widget-border, var(--vscode-panel-border));
        border-radius: 4px;
        background: var(--vscode-editorWidget-background, transparent);
      }
      .report .kpi-value {
        font-size: 1.6em;
        font-weight: 600;
        line-height: 1.2;
      }
      .report .kpi-label {
        color: var(--escurel-muted);
      }
      .report {
        container-type: inline-size;
      }
      .report table {
        border-collapse: collapse;
        margin: 6px 0;
        width: 100%;
      }
      .report .constants {
        color: var(--escurel-muted);
        margin: 2px 0 8px;
      }
      .report th,
      .report td {
        text-align: left;
        padding: 4px 10px;
        border-bottom: 1px solid var(--vscode-widget-border, var(--vscode-panel-border));
      }
      .report th {
        color: var(--escurel-muted);
        font-weight: 600;
      }
      /* On a narrow page a row would run off the edge: each row becomes a small card, a column's name
         above its value, laid out as many to a line as fit. */
      @container (max-width: 760px) {
        .report table,
        .report tbody,
        .report tr,
        .report td {
          display: block;
        }
        .report thead {
          display: none;
        }
        .report tr {
          display: grid;
          grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
          gap: 2px 12px;
          padding: 8px 4px;
          border-bottom: 1px solid var(--vscode-widget-border, var(--vscode-panel-border));
        }
        .report td {
          border: 0;
          padding: 2px 6px;
        }
        .report td::before {
          content: attr(data-label);
          display: block;
          color: var(--escurel-muted);
          font-size: 0.85em;
        }
      }
      .thread-strip {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        margin: 8px 0;
        padding: 4px 8px;
        border: 1px solid var(--vscode-widget-border, var(--vscode-contrastBorder, transparent));
        border-radius: 3px;
        color: var(--vscode-descriptionForeground);
      }
      .thread-strip button {
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
      }
      .run-status.failed,
      .run-status.dead_letter,
      .run-status.cancelled {
        color: var(--vscode-errorForeground);
      }

      .unset-fields {
        margin-top: 8px;
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      .unset-fields summary {
        cursor: pointer;
        user-select: none;
        padding: 2px 0;
      }
      .unset-fields-list {
        margin-top: 4px;
      }
      .report-meta {
        margin-top: 8px;
      }
      .report-meta-strip {
        display: flex;
        flex-wrap: wrap;
        gap: 6px;
        align-items: center;
      }
      .report-meta-pill {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        padding: 2px 9px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-editorWidget-background, var(--vscode-editor-background));
        color: var(--escurel-muted);
        font-size: 0.82em;
      }
      .report-props {
        margin-top: 6px;
        color: var(--escurel-muted);
        font-size: 0.86em;
      }
      .report-props summary {
        cursor: pointer;
        user-select: none;
      }
      .report-body-section {
        margin-top: 10px;
      }
      .report-body {
        border: 0;
        padding: 0;
      }
      .summary {
        white-space: pre-wrap;
      }
      .body {
        border: 1px solid var(--escurel-border);
        border-radius: 2px;
        padding: 8px 12px;
      }
      .actions {
        display: flex;
        flex-wrap: wrap;
        gap: 8px;
      }
      .status {
        padding: 24px;
        color: var(--escurel-muted);
      }
      .error {
        color: var(--vscode-errorForeground);
      }
    `]}static{this.properties={model:{attribute:!1},error:{attribute:!1},hostCapabilities:{attribute:!1},view:{state:!0}}}can(e){return he(this.hostCapabilities,e)}saveNote(e){let t=e==="auto"&&!this.savesAreDrafts;return this.can("show-raw")?t?"This form is read-only. Switch to Markdown to edit. Saving applies your change directly.":"This form is read-only. Switch to Markdown to edit; a save is held as your draft until you promote it.":"This view is read-only."}connectedCallback(){super.connectedCallback(),this.addEventListener("escurel-wikilink",e=>this.onWikilink(e))}onWikilink(e){this.send({type:"open-wikilink",wikilink:e.detail})}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}showRaw(){this.view="markdown",this.send({type:"show-raw"})}start(e,t){if(t==="skill")return this.send({type:"view-skill",skill:e});this.send({type:"start-skill",skill:e,mode:t})}reportSection(e){let t=e.views.filter(s=>s.kind==="kpi"),i=e.views.filter(s=>s.kind==="table");return o`<section class="report">
      <h2>${e.title}</h2>
      ${t.length?o`<div class="kpis">
              ${t.map(s=>o`<div class="kpi">
                    <div class="kpi-value">${s.value}</div>
                    <div class="kpi-label">${s.label}</div>
                  </div>`)}
            </div>`:c}
      ${i.map(s=>o`${s.constants?.length?o`<p class="muted constants">
                    Same on every row: ${s.constants.map(([a,d])=>`${a} ${d}`).join(" \xB7 ")}
                  </p>`:c}
            <table>
              <thead>
                <tr>
                  ${s.columns.map(a=>o`<th scope="col">${a}</th>`)}
                </tr>
              </thead>
              <tbody>
                ${s.rows.map(a=>o`<tr>
                      ${a.map((d,l)=>o`<td data-label=${s.columns[l]??""}>${d}</td>`)}
                    </tr>`)}
              </tbody>
            </table>

            ${s.more?o`<p class="muted more">${s.more} more not shown</p>`:c}`)}
      ${e.chartsNote?o`<p class="muted charts-note">The chart for this report is not drawn in this view.</p>`:c}
    </section>`}sourceStrip(e,t){let i=ts(e);return o`<div class="source-strip ${i.problem?"problem":""}" role="note">
      <div class="head">
        <strong>${lt()} ${i.headline}</strong>
        ${i.chips.map(s=>o`<span class="chip external" title=${s.title}>${lt()} ${s.label}</span>`)}
        <span class="spacer"></span>
        ${i.notes.action&&this.can("show-raw")?o`<button
                class="add-note"
                title="Open the Markdown tab, where your notes live"
                @click=${()=>this.showRaw()}
              >
                ${i.notes.action}
              </button>`:c}
        ${(this.can("propose-write-back")?e.writableColumns??[]:[]).map(s=>o`<button
              class="propose"
              title="Propose a change to ${s} in the source. A reviewer approves it before the source is touched."
              @click=${()=>this.send({type:"propose-write-back",field:s})}
            >
              Change ${s}…
            </button>`)}
      </div>
      <div class="notes">${i.notes.text}</div>
      ${i.issue?o`<div class="issue" title=${i.issue.detail}>
              ${i.issue.text}
              ${i.issue.retry&&this.can("refresh")?o`<button class="retry" @click=${()=>this.send({type:"refresh"})}>
                      Retry
                    </button>`:c}
            </div>`:c}
      ${t?this.writeBackLine(t):c}
    </div>`}writeBackLine(e){let t=e.outcome==="failed"||e.outcome==="rejected"||e.outcome==="conflict",i=ns(e.outcome),s=i.tone==="ok"?Oe():i.tone==="pending"?ut():ct();return o`<div class="write-back ${t?"problem":""}" role="status">
      <span class="lead">${s}<span>${i.word}</span></span
      >${rs(e)}
    </div>`}render(){if(this.error)return o`<div class="status error">${this.error}</div>`;let e=this.model;if(!e)return o`<div class="status">Loading…</div>`;let t=e.skill.autonomy;return o`
      ${this.hideViewToggle||!this.can("show-raw")?c:o`<header>
            <span class="toggle" role="group" aria-label="View">
              <button
                aria-pressed=${this.view==="page"?"true":"false"}
                @click=${()=>this.view="page"}
              >
                Page
              </button>
              <button
                aria-pressed=${this.view==="markdown"?"true":"false"}
                @click=${this.showRaw}
              >
                Markdown
              </button>
            </span>
          </header>`}
      <h1>${e.title}</h1>
      <div class="meta-bar">
        <span class="skill-inline">
          ${this.can("view-skill")?o`<button
                class="skill-link"
                title="View skill"
                @click=${()=>this.send({type:"view-skill",skill:e.skill.id})}
              >
                ${e.skill.id}
              </button>`:e.skill.id}
        </span>
        <span class="meta-dot" aria-hidden="true">·</span>
        <span class="gate ${t}" title=${fd(t)}>${gd(t)}</span>
        ${e.skill.readOnly?o`<span class="chip">${e.skill.layer} · read-only</span>`:c}
        ${!this.hasSideRail&&e.lastWrittenBy?o`<span class="meta-dot" aria-hidden="true">·</span><span>Updated by ${e.lastWrittenBy}</span>`:c}
        ${!this.hasSideRail&&this.can("show-runs")?o`<button
              class="runs-link show-runs"
              title="Open Runs, showing only the runs that worked on this record"
              @click=${()=>this.send({type:"show-runs"})}
            >
              Runs
            </button>`:c}
        ${e.chat&&this.can("ask-about-record")?o`<button
              class="runs-link ask-record"
              title="Open Chat about this record: it is the context of every question"
              @click=${()=>this.send({type:"ask-about-record"})}
            >
              Ask about this record
            </button>`:c}
      </div>
      ${this.hasSideRail?c:o`<details class="page-meta">
            <summary>Page details</summary>
            <div>
              page id ${e.pageId} · data from ${sr(e.skill.backend)}
              ${(e.skill.summary??e.skill.description)?.trim()?o` — ${(e.skill.summary??e.skill.description).trim()}`:c}
            </div>
            ${e.source&&!e.thread?o`<p class="muted no-thread-note">${is(!0,!1)}</p>`:c}
            ${e.skill.facts?.length?o`<div class="skill-facts">
                  ${e.skill.stale?o`<span class="stale-badge">Stale</span>`:c}
                  ${e.skill.facts.filter(i=>i!=="stale").join(" \xB7 ")}
                </div>`:c}
          </details>`}
      ${e.viewer&&this.can("view-skill")?o`<div class="viewer">
              ${e.report?"Figures from":"Chart:"}
              <button
                class="open-report"
                @click=${()=>this.send({type:"view-skill",skill:e.viewer.report})}
              >
                ${e.viewer.report}
              </button>
              ${e.report?c:"(rendered by Peacock)"}
            </div>`:c}
      ${!this.hasSideRail&&e.thread&&this.can("open-thread")&&this.can("open-run")?o`<div class="thread-strip">
              <span>Thread</span>
              <button
                class="open-thread"
                aria-label="Open thread for this page's last run"
                @click=${()=>this.send({type:"open-thread",rootEventId:e.thread.rootEventId})}
              >
                Open thread
              </button>
              <span aria-hidden="true">→</span>
              <button
                class="open-run"
                title=${e.thread.runId}
                @click=${()=>this.send({type:"open-run",runId:e.thread.runId})}
              >
                Open run
              </button>
              ${e.thread.runStatus?o`<span class="run-status ${e.thread.runStatus}"
                      >${ye(e.thread.runStatus)}</span
                    >`:c}
              <span aria-hidden="true">→</span>
              <span>this page</span>
            </div>`:c}
      ${e.source?this.sourceStrip(e.source,e.writeBack):e.writeBack?this.writeBackLine(e.writeBack):c}

      ${(()=>{let i=u=>u.value===null||u.value===void 0||typeof u.value=="string"&&u.value.trim()===""||Array.isArray(u.value)&&u.value.length===0||!u.links?.length&&(u.display??"").trim()==="";if(!e.editable&&!!e.renderedViz?.length){let u=e.fields.filter(y=>!i(y)&&y.name!=="title"&&y.name!=="summary"),v=[],f=new Set;for(let y of u){let w=y.name.toLowerCase()==="tags",b=bd(y.name,y.label);if(Array.isArray(y.value)){let _=y.value.map(E=>String(E??"").trim()).filter(Boolean),T=0;for(let E of _)v.length<8&&(v.push({label:b,value:E,isTag:w}),T++);_.length>0&&T===_.length&&f.add(y.name)}else y.display.trim()&&v.length<8&&(v.push({label:b,value:y.display.trim()}),f.add(y.name))}let x=u.filter(y=>!f.has(y.name));return!v.length&&!x.length?c:o`<section class="report-meta">
            ${v.length?o`<div class="report-meta-strip">
                  ${v.map(y=>y.isTag?o`<span class="report-meta-pill" title=${`Tag: ${y.value}`}>#${y.value}</span>`:o`<span class="report-meta-pill"><strong>${y.label}</strong>${y.value}</span>`)}
                </div>`:c}
            ${x.length?o`<details class="report-props">
                  <summary>More properties (${x.length})</summary>
                  <div class="unset-fields-list">
                    ${x.map(y=>o`<escurel-field
                          .field=${y}
                          ?editable=${!1}
                          ?source=${lr(e.source,y)}
                        ></escurel-field>`)}
                  </div>
                </details>`:c}
          </section>`}let a=!e.editable&&!e.source,l=!e.editable?e.fields.filter(u=>u.name!=="title"&&u.name!=="name"):e.fields,p=a?l.filter(u=>u.required||!i(u)):l.filter(u=>e.editable||!i(u)||u.required),h=e.editable?[]:l.filter(u=>!u.required&&i(u));return p.length||h.length?o`<section class="fields">
              ${p.map(u=>o`<escurel-field
                    .field=${u}
                    ?editable=${e.editable}
                    ?source=${lr(e.source,u)}
                  ></escurel-field>`)}
              ${h.length?o`<details class="unset-fields">
                    <summary>
                      + ${h.length} unset optional field${h.length===1?"":"s"}
                    </summary>
                    <div class="unset-fields-list">
                      ${h.map(u=>o`<escurel-field
                            .field=${u}
                            ?editable=${e.editable}
                            ?source=${lr(e.source,u)}
                          ></escurel-field>`)}
                    </div>
                  </details>`:c}
              ${e.editable?o`<p class="muted readonly-note">Editing a field updates your live draft.</p>`:c}
            </section>`:c})()}

      ${e.report?this.reportSection(e.report):c}
      ${e.augment&&this.can("augment-action")?o`<escurel-augment
              .view=${e.augment}
              .result=${this.augmentResult}
              @augment-action=${i=>this.send({type:"augment-action",id:i.detail.id})}
              @augment-form=${i=>this.send({type:"augment-form",id:i.detail.id,values:i.detail.values})}
            ></escurel-augment>`:c}
      ${e.preview?o`<section>
              <h2>${lt()}Source data · read-only</h2>
              <escurel-source-preview
                .preview=${e.preview}
                .resource=${e.resource}
                @open-original=${()=>this.send({type:"open-original"})}
              ></escurel-source-preview>
            </section>`:c}
      ${e.summary?o`<section>
              <h2>Summary <span class="muted">agent-written</span></h2>
              <div class="summary">${e.summary}</div>
            </section>`:c}

      ${vd(e.body,e.preview)?c:o`<section class=${!e.editable&&e.renderedViz?.length?"report-body-section":""}>
              ${!e.editable&&e.renderedViz?.length?c:o`<h2>${e.preview?.kind==="document"?"Notes":"Body"}</h2>`}
              <div class=${`body md ${!e.editable&&e.renderedViz?.length?"report-body":""}`}>
                ${G(e.body,e.charts?new Map(Object.entries(e.charts)):void 0,e.renderedViz)}
              </div>
            </section>`}

      ${!this.hasSideRail&&e.actions.length&&this.can("start-skill")?o`<section>
              <h2>Follow-ups <span class="muted">declared by skill ${e.skill.id}</span></h2>
              <div class="actions">
                ${e.actions.map(i=>o`<escurel-split-button
                      class="skill-button"
                      noun="skill"
                      .label=${i.label}
                      title=${i.skill==="evolve_run"?"Review the problem revision and make an experiment plan":`Starts skill ${i.skill} with an agent on this page`}
                      .header=${`skill ${i.skill}`}
                      .items=${i.skill==="evolve_run"?pd:es(i.skill)?hd:ud}
                      @primary=${()=>this.start(i.skill,i.skill==="evolve_run"?"plan":"background")}
                      @select=${s=>this.start(i.skill,s.detail)}
                    ></escurel-split-button>`)}
              </div>
            </section>`:c}
    `}};g([k({attribute:!1})],ke.prototype,"model",2),g([k({attribute:!1})],ke.prototype,"error",2),g([k({attribute:!1})],ke.prototype,"augmentResult",2),g([k({type:Boolean})],ke.prototype,"hideViewToggle",2),g([k({type:Boolean})],ke.prototype,"hasSideRail",2),g([k({attribute:!1})],ke.prototype,"hostCapabilities",2),g([k({type:Boolean})],ke.prototype,"savesAreDrafts",2),g([m()],ke.prototype,"view",2);customElements.define("escurel-page-as-ui",ke);var gt=class extends P{static{this.properties={model:{attribute:!1},error:{type:String},hostCapabilities:{attribute:!1}}}static{this.styles=[B,M`
      :host {
        padding: 12px 20px 40px;
      }
      .title-row {
        display: flex;
        align-items: baseline;
        gap: 12px;
        flex-wrap: wrap;
      }
      .title-row .show-markdown {
        font-size: 0.85em;
        color: var(--escurel-muted);
      }
      .nothing-yet {
        margin-top: 18px;
      }
      h1 {
        font-size: 1.5em;
        margin: 8px 0 2px;
      }
      h2 {
        font-size: 1em;
        margin: 0 0 6px;
        display: flex;
        gap: 8px;
        align-items: baseline;
      }
      section {
        margin-top: 18px;
      }
      .kind {
        color: var(--escurel-skill);
        font-weight: 600;
      }
      .lede {
        margin: 2px 0 0;
      }
      .stale-badge {
        border: 1px solid var(--vscode-editorWarning-foreground);
        color: var(--vscode-editorWarning-foreground);
        border-radius: 3px;
        padding: 0 5px;
        margin-right: 6px;
        font-weight: 600;
      }
      .provenance {
        color: var(--escurel-muted);
        font-size: 0.85em;
        margin-top: 4px;
      }
      dl.facts {
        display: grid;
        grid-template-columns: max-content 1fr;
        gap: 2px 14px;
        margin: 0;
      }
      dl.facts dt {
        color: var(--escurel-muted);
      }
      dl.facts dd {
        margin: 0;
      }
      table {
        border-collapse: collapse;
        width: 100%;
      }
      th,
      td {
        text-align: left;
        padding: 3px 12px 3px 0;
        vertical-align: top;
        border-bottom: 1px solid var(--escurel-border);
      }
      th {
        color: var(--escurel-muted);
        font-weight: 600;
      }
      ul.rows {
        list-style: none;
        padding: 0;
        margin: 0;
      }
      ul.rows li {
        display: flex;
        gap: 10px;
        align-items: baseline;
        padding: 2px 0;
      }
      .link {
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
        padding: 0;
        border: none;
      }
      .state {
        font-size: 0.85em;
        border: 1px solid var(--escurel-border);
        border-radius: 9px;
        padding: 0 6px;
      }
      .state.waiting {
        color: var(--escurel-event);
      }
      .state.done {
        color: var(--escurel-run);
      }
      .actions {
        display: flex;
        gap: 8px;
        flex-wrap: wrap;
      }
      .actions button {
        border-color: var(--escurel-skill);
      }
      details.schema-disclosure {
        margin-top: 18px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        padding: 8px 12px;
      }
      details.schema-disclosure > summary {
        cursor: pointer;
        font-weight: 600;
        font-size: 0.92em;
        color: var(--escurel-muted);
      }
      .status.error {
        color: var(--vscode-errorForeground);
      }
    `]}can(r){return he(this.hostCapabilities,r)}send(r){this.dispatchEvent(new CustomEvent("escurel-message",{detail:r,bubbles:!0,composed:!0}))}render(){if(this.error)return o`<div class="status error">${this.error}</div>`;let r=this.model;if(!r)return o`<div class="status">Loading…</div>`;let e=[r.fields.length?"":"no fields declared",r.instances.items.length?"":"no records yet",r.runs.length?"":"no runs yet"].filter(Boolean);return o`
      <span class="kind">Skill</span>
      <div class="title-row">
        <h1>${r.title}</h1>
        ${this.can("show-raw")?o`<button
              class="show-markdown"
              title="Open the skill's Markdown source"
              @click=${()=>this.send({type:"show-raw"})}
            >
              Show Markdown
            </button>`:c}
      </div>
      <p class="lede">${r.summary??r.description}</p>
      ${r.facts.some(t=>t.label==="Role"&&t.value==="report")?o`<p class="muted report-note">
              This skill is a report: it draws the data of a record (for example a chart). It is
              never run, so it has no threads. Open a record that uses it to see it.
            </p>`:c}
      ${r.summary&&r.description!==r.summary?o`<p class="muted">${r.description}</p>`:c}
      ${r.provenance.length?o`<div class="provenance">
              ${r.stale?o`<span class="stale-badge">Stale</span>`:c}
              ${r.provenance.filter(t=>t!=="stale").join(" \xB7 ")}
            </div>`:c}

      ${r.instances.items.length?o`<section class="instances">
              <h2>
                Records
                <span class="muted"
                  >${r.instances.items.length}${r.instances.more?"+":""}</span
                >
              </h2>
              <ul class="rows">
                ${r.instances.items.map(t=>o`<li>
                      ${this.can("open-page")?o`<button
                            class="link"
                            @click=${()=>this.send({type:"open-page",pageId:t.pageId})}
                          >
                            ${t.title}
                          </button>`:t.title}
                    </li>`)}
              </ul>
            </section>`:c}
      ${r.actions.length||r.declaredActions?.length?o`<section class="follow-ups">
              <h2>
                Actions <span class="muted">declared by this skill</span>
              </h2>
              ${r.actions.length&&this.can("start-skill")?o`<div class="actions">
                    ${r.actions.map((t,i)=>o`<button
                          class=${i===0?"primary":""}
                          title=${`Starts skill ${t.skill}; you pick the record it works on`}
                          @click=${()=>this.send({type:"start-skill",skill:t.skill,mode:"run"})}
                        >
                          ${t.label} → ${t.skill}
                        </button>`)}
                  </div>`:c}
              ${(()=>{let t=(r.declaredActions??[]).filter(i=>!this.can("start-skill")||!r.actions.some(s=>s.label===i.label&&s.skill===i.event));return t.length?o`<ul class="rows">
                  ${t.map(i=>o`<li>
                        <span class="chip">${i.kind}</span>
                        <strong>${i.label}</strong>
                        <span class="muted">${i.event?`\u2192 ${i.event}`:i.prompt??i.name}</span>
                      </li>`)}
                </ul>`:c})()}
            </section>`:c}
      ${r.runs.length?o`<section class="runs">
              <h2>Recent runs <span class="muted">latest events for this skill</span></h2>
              <ul class="rows">
                ${r.runs.map(t=>o`<li>
                      <span class="state ${t.state}">${t.state}</span>
                      ${this.can("open-thread")?o`<button
                            class="link"
                            @click=${()=>this.send({type:"open-thread",rootEventId:t.rootEventId})}
                          >
                            ${t.title}
                          </button>`:t.title}
                      ${t.runId&&this.can("open-run")?o`<button
                              class="link open-run"
                              @click=${()=>this.send({type:"open-run",runId:t.runId})}
                            >
                              Open run
                            </button>`:c}
                      <span class="muted">${hr(t.at)}</span>
                    </li>`)}
              </ul>
            </section>`:c}
      <details class="schema-disclosure">
        <summary>
          Schema &amp; fields${r.fields.length?` (${r.fields.length})`:""}
        </summary>
        <section class="about">
          <h2>
            About ${r.readOnly?o`<span class="chip">${lt()} read-only</span>`:c}
          </h2>
          <dl class="facts">
            ${r.facts.map(t=>o`<dt title=${t.hint??c}>${t.label}</dt>
                  <dd>${t.value}</dd>`)}
          </dl>
        </section>
        ${r.fields.length?o`<section class="fields">
                <h2>Fields <span class="muted">what each ${r.id} record holds</span></h2>
                <table>
                  <thead>
                    <tr>
                      <th>Field</th>
                      <th>Needed</th>
                      <th>Holds</th>
                    </tr>
                  </thead>
                  <tbody>
                    ${r.fields.map(t=>o`<tr>
                          <td>
                            ${t.label}${t.description?o`<div class="muted">${t.description}</div>`:c}
                          </td>
                          <td>${t.required?"required":"optional"}</td>
                          <td>${t.detail}</td>
                        </tr>`)}
                  </tbody>
                </table>
              </section>`:c}
      </details>
      ${e.length?o`<p class="muted nothing-yet">${xd(e)}.</p>`:c}
    `}};g([k({attribute:!1})],gt.prototype,"model",2),g([k()],gt.prototype,"error",2),g([k({attribute:!1})],gt.prototype,"hostCapabilities",2);function xd(n){let r=n.length>1?`${n.slice(0,-1).join(", ")} and ${n.at(-1)}`:n[0]??"";return r.charAt(0).toUpperCase()+r.slice(1)}customElements.define("escurel-skill-page",gt);var _r=class extends P{static{this.styles=[B,M`
      :host {
        padding: 12px 20px 40px;
      }
      .status {
        color: var(--escurel-muted);
      }
    `]}send(r){this.dispatchEvent(new CustomEvent("escurel-message",{detail:r,bubbles:!0,composed:!0}))}render(){return this.view?o`<escurel-augment
      .view=${{...this.view,forms:[],actions:[]}}
      @augment-action=${r=>this.send({type:"augment-action",id:r.detail.id})}
    ></escurel-augment>`:o`<div class="status">Loading…</div>`}};g([k({attribute:!1})],_r.prototype,"view",2);customElements.define("escurel-review-preview",_r);var yd=1,Ne=class extends P{constructor(){super(...arguments);this.runtimes=[];this.selection={};this.compact=!1;this.expanded=!1;this.datalistId=`escurel-model-presets-${yd++}`}static{this.styles=[B,M`
      :host {
        display: block;
        min-width: 0;
        width: 100%;
        box-sizing: border-box;
      }
      :host([compact]:not([expanded])) {
        display: inline-block;
        width: auto;
        max-width: 100%;
      }
      .shell {
        border: 1px solid var(--escurel-border);
        border-radius: 7px;
        background: var(--vscode-editor-background, #ffffff);
        color: var(--vscode-foreground, #0f172a);
        transition: border-color 120ms ease;
        min-width: 0;
        box-sizing: border-box;
      }
      .shell.tone-warn {
        border-color: color-mix(in srgb, var(--escurel-event, #b45309) 42%, var(--escurel-border));
        background: color-mix(in srgb, var(--escurel-event, #b45309) 4%, var(--vscode-editor-background, #ffffff));
      }
      .shell.tone-error {
        border-color: color-mix(in srgb, var(--escurel-run-failed, #b91c1c) 45%, var(--escurel-border));
        background: color-mix(in srgb, var(--escurel-run-failed, #b91c1c) 4%, var(--vscode-editor-background, #ffffff));
      }
      .summary-row {
        display: flex;
        align-items: center;
        min-height: 28px;
        gap: 4px;
        padding: 0 4px 0 0;
        min-width: 0;
      }
      .summary-btn {
        flex: 1 1 auto;
        min-width: 0;
        min-height: 28px;
        display: flex;
        align-items: center;
        gap: 6px;
        padding: 4px 6px 4px 9px;
        border: none;
        border-radius: 6px;
        background: transparent;
        color: inherit;
        text-align: left;
        font-size: 12px;
        line-height: 1.3;
        cursor: pointer;
      }
      .summary-btn:hover {
        background: color-mix(in srgb, var(--vscode-foreground, #0f172a) 4%, transparent);
      }
      .summary-text {
        flex: 1 1 auto;
        min-width: 0;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        font-weight: 500;
      }
      .chevron {
        flex: none;
        font-size: 11px;
        color: var(--escurel-muted);
        margin-left: 2px;
      }
      .status-mark {
        flex: none;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: 10px;
        font-size: 10px;
        line-height: 1;
      }
      .status-mark.ok {
        color: var(--escurel-run, #047857);
      }
      .status-mark.warn {
        color: var(--escurel-event, #b45309);
      }
      .status-mark.error {
        color: var(--escurel-run-failed, #b91c1c);
      }
      .status-mark.offline {
        color: var(--escurel-muted);
      }
      .inline-start-btn {
        flex: none;
        font-size: 11.5px;
        font-weight: 600;
        padding: 2px 8px;
        border-radius: 5px;
        border: 1px solid color-mix(in srgb, var(--escurel-event, #b45309) 38%, var(--escurel-border));
        background: color-mix(in srgb, var(--escurel-event, #b45309) 10%, var(--vscode-editor-background, #ffffff));
        color: var(--escurel-event, #b45309);
        white-space: nowrap;
        cursor: pointer;
      }
      .inline-start-btn:hover {
        background: color-mix(in srgb, var(--escurel-event, #b45309) 16%, var(--vscode-editor-background, #ffffff));
      }
      .tray {
        border-top: 1px solid var(--escurel-border);
        padding: 9px 10px 8px;
        display: flex;
        flex-direction: column;
        gap: 8px;
      }
      .grid {
        display: grid;
        grid-template-columns: 60px minmax(0, 1fr);
        gap: 6px 8px;
        align-items: center;
      }
      .grid label {
        font-size: 11.5px;
        font-weight: 500;
        color: var(--escurel-muted);
        white-space: nowrap;
      }
      .grid select,
      .grid input[type='text'] {
        width: 100%;
        min-width: 0;
        box-sizing: border-box;
        font: inherit;
        font-size: 12px;
        height: 26px;
        padding: 2px 7px;
        border-radius: 5px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, #ffffff);
        color: var(--vscode-input-foreground, #0f172a);
      }
      .grid select:focus-visible,
      .grid input[type='text']:focus-visible {
        outline: 1.5px solid var(--vscode-focusBorder, #0b4f4a);
        outline-offset: 0;
        border-color: var(--vscode-focusBorder, #0b4f4a);
      }
      .grid select:disabled,
      .grid input[type='text']:disabled {
        opacity: 0.65;
        background: var(--vscode-sideBar-background, #f8fafc);
        color: var(--escurel-muted);
        cursor: not-allowed;
      }
      .route-note {
        font-size: 11.5px;
        line-height: 1.35;
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
      }
      .route-note.warn {
        color: var(--escurel-event, #b45309);
      }
      .route-note.error {
        color: var(--escurel-run-failed, #b91c1c);
      }
      .route-note.offline {
        color: var(--escurel-muted);
      }
      .tray-footer {
        display: flex;
        justify-content: flex-end;
        align-items: center;
        gap: 8px;
      }
      .link-btn {
        background: none;
        border: none;
        padding: 0;
        font-size: 11.5px;
        font-weight: 500;
        color: var(--vscode-textLink-foreground, #0b4f4a);
        cursor: pointer;
        text-decoration: underline;
      }
      .link-btn:hover {
        color: var(--vscode-textLink-activeForeground, #093e3a);
      }
    `]}get evaluation(){return te(this.skill,this.selection,this.runtimes)}emitChange(e){this.selection=e;let t=te(this.skill,e,this.runtimes);this.dispatchEvent(new CustomEvent("escurel-target-change",{detail:{selection:e,evaluation:t},bubbles:!0,composed:!0}))}emitStartRunner(e){e.stopPropagation(),this.dispatchEvent(new CustomEvent("escurel-start-runner",{bubbles:!0,composed:!0}))}onRunnerChange(e){let t=e.trim()||void 0,i={...this.selection};t?i.runnerId=t:delete i.runnerId;let s=te(this.skill,i,this.runtimes);t&&i.harness&&!s.harnessChoices.some(d=>d.name===i.harness)&&delete i.harness;let a=te(this.skill,i,this.runtimes);a.modelPolicy.mode==="locked"&&i.model&&delete i.model,a.modelPolicy.mode==="select"&&i.model&&!a.modelPolicy.options.includes(i.model)&&delete i.model,i.thinking&&(!a.thinkingPolicy.supported||!a.thinkingPolicy.levels.includes(i.thinking))&&delete i.thinking,this.emitChange(i)}onHarnessChange(e){let t=e.trim()||void 0,i={...this.selection};t?i.harness=t:delete i.harness;let s=te(this.skill,i,this.runtimes);i.thinking&&(!s.thinkingPolicy.supported||!s.thinkingPolicy.levels.includes(i.thinking))&&delete i.thinking,this.emitChange(i)}onModelChange(e){let t=e.trim()||void 0,i={...this.selection};t?i.model=t:delete i.model,this.emitChange(i)}onThinkingChange(e){let t=e.trim()||void 0,i={...this.selection};t?i.thinking=t:delete i.thinking,this.emitChange(i)}onReset(){this.emitChange({})}statusGlyph(e){switch(e){case"ok":return"\u25CF";case"warn":return"\u25B2";case"error":return"!";case"offline":return"\u25CB"}}render(){let e=this.evaluation,t=e.runners.filter(b=>b.online&&b.compatible),i=e.runners.filter(b=>!b.online&&b.compatible),s=e.runners.filter(b=>!b.compatible),a=this.selection.runnerId?.trim()||"",d=!!(a&&i.some(b=>b.runnerId===a)),l=!!(a&&!e.runners.some(b=>b.runnerId===a)),p=i.filter(b=>b.runnerId!==a),h=e.harnessChoices.length>1||!!this.selection.harness||e.status==="invalid",u=this.selection.harness?.trim()||"",v=this.selection.model?.trim()||"",f=this.selection.thinking??"",x=e.resolvedRunner?.default_harness??e.harnessChoices[0]?.name,y=e.resolvedRunner?(e.resolvedRunner.harnesses??[]).find(b=>b.name===(u||e.effectiveHarness))?.default_model??void 0:void 0,w=e.resolvedRunner?.default_thinking??void 0;return o`
      <div class=${`shell tone-${e.tone}`} data-route-status=${e.status}>
        <div class="summary-row">
          <button
            type="button"
            class="summary-btn"
            aria-expanded=${this.expanded?"true":"false"}
            title=${e.detail?`${e.summary} \u2014 ${e.detail}`:e.summary}
            @click=${()=>{this.expanded=!this.expanded}}
          >
            <span class=${`status-mark ${e.tone}`} aria-hidden="true"
              >${this.statusGlyph(e.tone)}</span
            >
            <span class="summary-text">${e.summary}</span>
            <span class="chevron" aria-hidden="true">${this.expanded?"\u25BE":"\u25B8"}</span>
          </button>
          ${e.canStartRunner?o`<button
                type="button"
                class="inline-start-btn"
                data-action="start-runner"
                @click=${b=>this.emitStartRunner(b)}
              >
                Start Runner
              </button>`:c}
        </div>

        ${this.expanded?o`
              <div class="tray">
                <div class="grid">
                  <label for="rt-runner">Runner</label>
                  <select
                    id="rt-runner"
                    data-field="runner"
                    aria-label="Runner"
                    .value=${a}
                    @change=${b=>this.onRunnerChange(b.target.value)}
                  >
                    <option value="" ?selected=${a===""}>
                      ${e.eligibleRunners.length>1&&!a?`Auto (${e.eligibleRunners.length} eligible)`:"Auto"}
                    </option>
                    ${t.map(b=>{let _=[b.defaultHarness,b.defaultModel].filter(Boolean).join(" \xB7 "),T=[b.runtime.exclusive?"exclusive":"",_].filter(Boolean).join(" \xB7 ");return o`<option
                        value=${b.runnerId}
                        ?selected=${a===b.runnerId}
                      >
                        ${b.displayName}${T?` (${T})`:""}
                      </option>`})}
                    ${d?(()=>{let b=i.find(_=>_.runnerId===a);return o`<option value=${b.runnerId} ?selected=${!0}>
                            ${b.displayName} (offline${b.offlineAge?`, ${b.offlineAge}`:""})
                          </option>`})():c}
                    ${l?o`<option value=${a} ?selected=${!0}>
                          ${a} (offline)
                        </option>`:c}
                    ${p.length?o`<optgroup label="Offline">
                          ${p.map(b=>o`<option value=${b.runnerId} disabled>
                              ${b.displayName} (offline${b.offlineAge?`, ${b.offlineAge}`:""})
                            </option>`)}
                        </optgroup>`:c}
                    ${s.length?o`<optgroup label="Incompatible">
                          ${s.map(b=>o`<option
                              value=${b.runnerId}
                              ?disabled=${a!==b.runnerId}
                              ?selected=${a===b.runnerId}
                            >
                              ${b.displayName}${b.incompatibleReason?` \u2014 ${b.incompatibleReason}`:""}
                            </option>`)}
                        </optgroup>`:c}
                  </select>

                  ${h?o`
                        <label for="rt-harness">Harness</label>
                        <select
                          id="rt-harness"
                          data-field="harness"
                          aria-label="Harness"
                          .value=${u}
                          @change=${b=>this.onHarnessChange(b.target.value)}
                        >
                          <option value="" ?selected=${u===""}>
                            ${x?`${x} (default)`:"Default"}
                          </option>
                          ${u&&!e.harnessChoices.some(b=>b.name===u)?o`<option value=${u} ?selected=${!0}>
                                ${u}
                              </option>`:c}
                          ${e.harnessChoices.map(b=>o`<option
                              value=${b.name}
                              ?selected=${u===b.name}
                            >
                              ${b.name}
                            </option>`)}
                        </select>
                      `:c}

                  <label for="rt-model">Model</label>
                  ${e.modelPolicy.mode==="locked"?o`<input
                        id="rt-model"
                        type="text"
                        data-field="model"
                        aria-label="Model"
                        disabled
                        value=""
                        placeholder="Locked by runner"
                      />`:e.modelPolicy.mode==="select"?o`<select
                          id="rt-model"
                          data-field="model"
                          aria-label="Model"
                          .value=${v}
                          @change=${b=>this.onModelChange(b.target.value)}
                        >
                          <option value="" ?selected=${v===""}>
                            ${y?`${y} (default)`:"Default"}
                          </option>
                          ${v&&!e.modelPolicy.options.includes(v)?o`<option value=${v} ?selected=${!0}>
                                ${v}
                              </option>`:c}
                          ${e.modelPolicy.options.map(b=>o`<option value=${b} ?selected=${v===b}>
                              ${b}
                            </option>`)}
                        </select>`:o`
                          <input
                            id="rt-model"
                            type="text"
                            data-field="model"
                            aria-label="Model"
                            list=${this.datalistId}
                            placeholder=${y||"Harness default"}
                            .value=${v}
                            @input=${b=>this.onModelChange(b.target.value)}
                          />
                          ${e.modelPolicy.options.length?o`<datalist id=${this.datalistId}>
                                ${e.modelPolicy.options.map(b=>o`<option value=${b}></option>`)}
                              </datalist>`:c}
                        `}

                  <label for="rt-thinking">Thinking</label>
                  <select
                    id="rt-thinking"
                    data-field="thinking"
                    aria-label="Thinking"
                    ?disabled=${!e.thinkingPolicy.supported}
                    .value=${e.thinkingPolicy.supported?f:""}
                    @change=${b=>this.onThinkingChange(b.target.value)}
                  >
                    ${e.thinkingPolicy.supported?o`
                          <option value="" ?selected=${f===""}>
                            ${w?`${Kr(w)} (default)`:"Default"}
                          </option>
                          ${e.thinkingPolicy.levels.map(b=>o`<option
                              value=${b}
                              ?selected=${f===b}
                            >
                              ${Kr(b)}
                            </option>`)}
                        `:o`<option value="">Not supported</option>`}
                  </select>
                </div>

                ${e.detail&&e.tone!=="ok"?o`<div class=${`route-note ${e.tone}`} role="status">
                      <span>${e.detail}</span>
                      ${e.status==="pinned_offline"?o`<button
                            type="button"
                            class="link-btn"
                            data-action="use-auto"
                            @click=${()=>this.onRunnerChange("")}
                          >
                            Use Auto
                          </button>`:c}
                    </div>`:c}

                ${e.hasOverrides?o`<div class="tray-footer">
                      <button
                        type="button"
                        class="link-btn"
                        data-action="reset-target"
                        @click=${()=>this.onReset()}
                      >
                        Reset
                      </button>
                    </div>`:c}
              </div>
            `:c}
      </div>
    `}};g([k({attribute:!1})],Ne.prototype,"skill",2),g([k({attribute:!1})],Ne.prototype,"runtimes",2),g([k({attribute:!1})],Ne.prototype,"selection",2),g([k({type:Boolean,reflect:!0})],Ne.prototype,"compact",2),g([k({type:Boolean,reflect:!0})],Ne.prototype,"expanded",2);customElements.get("escurel-run-target")||customElements.define("escurel-run-target",Ne);function kd(n){if(!n)return"";let r=J(n);if(!r)return"";let e=Math.max(0,Math.floor((Date.now()-r.getTime())/6e4));if(e<1)return"now";if(e<60)return`${e}m`;let t=Math.floor(e/60);return t<24?`${t}h`:`${Math.floor(t/24)}d`}function wd(n){let r=(n.rawStatus??n.status).toLowerCase();return r==="processed"||r==="done"?{label:"Done",tone:"ok"}:r==="planned"||r==="plan ready"?{label:"Plan",tone:"accent"}:r==="running"?{label:"Running",tone:"accent"}:r==="failed"||r==="dead_letter"||r==="gave up"||r==="cancelled"?{label:r==="cancelled"?"Cancelled":"Failed",tone:"bad"}:{label:n.status,tone:"warn"}}var U=class extends P{constructor(){super(...arguments);this.viewKind="home";this.pageId="";this.skillId="";this.skills=[];this.runtimes=[];this.followUpActions=[];this.recentRuns=[];this.links=[];this.aboutRows=[];this.technicalRows=[];this.canShowRuns=!1;this.canOpenRun=!1;this.selectedSkill="";this.selectedMode="run";this.targetSelection={};this.noteOpen=!1;this.noteText="";this.submitting=!1;this.errorMessage=""}static{this.styles=[B,M`
      :host {
        display: flex;
        flex-direction: column;
        min-width: 0;
        color: var(--vscode-foreground, #0f172a);
        background: var(--vscode-sideBar-background, #f8fafc);
        font-size: 12.5px;
      }
      .rail-header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        height: 38px;
        padding: 0 10px 0 14px;
        border-bottom: 1px solid var(--escurel-border);
        box-sizing: border-box;
        flex: none;
      }
      .section-title {
        font-size: 11px;
        font-weight: 600;
        text-transform: uppercase;
        letter-spacing: 0.05em;
        color: var(--escurel-muted);
        margin: 0;
      }
      .close-btn {
        width: 24px;
        height: 24px;
        padding: 0;
        border: none;
        border-radius: 5px;
        background: transparent;
        color: var(--escurel-muted);
        font-size: 15px;
        line-height: 1;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        cursor: pointer;
      }
      .close-btn:hover {
        background: var(--vscode-list-hoverBackground, #e2e8f0);
        color: var(--vscode-foreground, #0f172a);
      }
      .rail-section {
        padding: 12px 14px;
        border-bottom: 1px solid var(--escurel-border);
        display: flex;
        flex-direction: column;
        gap: 9px;
      }
      .rail-section:last-child {
        border-bottom: none;
      }
      .section-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
      }
      .run-grid {
        display: grid;
        grid-template-columns: 44px minmax(0, 1fr);
        gap: 7px 8px;
        align-items: center;
      }
      .run-grid label {
        font-size: 12px;
        font-weight: 500;
        color: var(--escurel-muted);
        white-space: nowrap;
      }
      .run-grid select {
        width: 100%;
        min-width: 0;
        height: 28px;
        padding: 2px 7px;
        font: inherit;
        font-size: 12px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, #ffffff);
        color: var(--vscode-input-foreground, #0f172a);
        box-sizing: border-box;
      }
      .run-grid select:focus-visible,
      .note-input:focus-visible {
        outline: 2px solid color-mix(in srgb, var(--vscode-focusBorder, #0b4f4a) 35%, transparent);
        outline-offset: 0;
        border-color: var(--vscode-focusBorder, #0b4f4a);
      }
      .segmented {
        display: grid;
        grid-template-columns: 1fr 1fr;
        padding: 2px;
        border-radius: 7px;
        background: color-mix(in srgb, var(--vscode-foreground, #0f172a) 5%, transparent);
        border: 1px solid var(--escurel-border);
        box-sizing: border-box;
      }
      .segmented button {
        border: 1px solid transparent;
        background: transparent;
        color: var(--escurel-muted);
        font-size: 12px;
        font-weight: 500;
        padding: 3px 8px;
        border-radius: 5px;
        cursor: pointer;
      }
      .segmented button[aria-pressed='true'] {
        background: var(--vscode-editor-background, #ffffff);
        border-color: var(--escurel-border);
        color: var(--vscode-foreground, #0f172a);
        font-weight: 600;
        box-shadow: 0 1px 2px color-mix(in srgb, #0f172a 7%, transparent);
      }
      .note-toggle {
        align-self: flex-start;
        background: none;
        border: none;
        padding: 0;
        font-size: 12px;
        color: var(--escurel-muted);
        cursor: pointer;
      }
      .note-toggle:hover {
        color: var(--vscode-foreground, #0f172a);
      }
      .note-input {
        width: 100%;
        min-height: 58px;
        box-sizing: border-box;
        font: inherit;
        font-size: 12px;
        padding: 6px 8px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, #ffffff);
        color: var(--vscode-input-foreground, #0f172a);
        resize: vertical;
      }
      .run-cta {
        width: 100%;
        height: 30px;
        border-radius: 7px;
        font-size: 12.5px;
        font-weight: 600;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        gap: 6px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-button-secondaryBackground, #f1f5f9);
        color: var(--vscode-button-secondaryForeground, #0f172a);
        cursor: pointer;
      }
      .run-cta.primary {
        background: var(--vscode-button-background, #0b4f4a);
        color: var(--vscode-button-foreground, #ffffff);
        border-color: transparent;
      }
      .run-cta.primary:hover:not(:disabled) {
        background: var(--vscode-button-hoverBackground, #093e3a);
      }
      .run-cta:disabled {
        opacity: 0.5;
        cursor: not-allowed;
      }
      .rail-banner {
        font-size: 11.5px;
        padding: 6px 8px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
      }
      .rail-banner.ok {
        color: var(--escurel-run, #047857);
        background: color-mix(in srgb, currentColor 8%, transparent);
        border-color: color-mix(in srgb, currentColor 28%, transparent);
      }
      .rail-banner.error {
        color: var(--escurel-run-failed, #b91c1c);
        background: color-mix(in srgb, currentColor 8%, transparent);
        border-color: color-mix(in srgb, currentColor 28%, transparent);
      }
      .link-btn {
        background: none;
        border: none;
        padding: 0;
        font-size: 11.5px;
        font-weight: 500;
        color: var(--vscode-textLink-foreground, #0b4f4a);
        cursor: pointer;
        text-decoration: underline;
      }
      .flat-list {
        list-style: none;
        margin: 0;
        padding: 0;
        display: flex;
        flex-direction: column;
        gap: 2px;
      }
      .run-row {
        width: 100%;
        display: flex;
        align-items: center;
        gap: 6px;
        padding: 4px 6px;
        margin: 0 -6px;
        width: calc(100% + 12px);
        border: none;
        border-radius: 6px;
        background: transparent;
        color: inherit;
        text-align: left;
        font-size: 12px;
        cursor: pointer;
        box-sizing: border-box;
      }
      .run-row:hover {
        background: var(--vscode-list-hoverBackground, #e2e8f0);
      }
      .run-dot {
        flex: none;
        font-size: 9px;
      }
      .run-dot.ok {
        color: var(--escurel-run, #047857);
      }
      .run-dot.accent {
        color: var(--vscode-textLink-foreground, #0b4f4a);
      }
      .run-dot.warn {
        color: var(--escurel-event, #b45309);
      }
      .run-dot.bad {
        color: var(--escurel-run-failed, #b91c1c);
      }
      .run-status {
        font-weight: 500;
        white-space: nowrap;
      }
      .run-harness {
        flex: 1 1 auto;
        min-width: 0;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        color: var(--escurel-muted);
      }
      .run-age {
        flex: none;
        color: var(--escurel-muted);
        font-variant-numeric: tabular-nums;
        font-size: 11.5px;
      }
      .run-arrow {
        flex: none;
        color: var(--escurel-muted);
      }
      .edge-link {
        width: calc(100% + 12px);
        margin: 0 -6px;
        padding: 4px 6px;
        border: none;
        border-radius: 6px;
        background: transparent;
        color: inherit;
        text-align: left;
        display: flex;
        align-items: center;
        gap: 6px;
        font-size: 12px;
        cursor: pointer;
        box-sizing: border-box;
      }
      .edge-link:hover {
        background: var(--vscode-list-hoverBackground, #e2e8f0);
      }
      .edge-dir {
        flex: none;
        color: var(--escurel-muted);
      }
      .edge-title {
        flex: 1 1 auto;
        min-width: 0;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .about-dl {
        display: grid;
        grid-template-columns: max-content minmax(0, 1fr);
        gap: 4px 12px;
        margin: 0;
        font-size: 12px;
      }
      .about-dl dt {
        color: var(--escurel-muted);
      }
      .about-dl dd {
        margin: 0;
        min-width: 0;
        overflow-wrap: anywhere;
      }
      details.tech-meta {
        margin-top: 2px;
        font-size: 11.5px;
        color: var(--escurel-muted);
      }
      details.tech-meta > summary {
        cursor: pointer;
        user-select: none;
      }
      details.tech-meta .about-dl {
        margin-top: 6px;
        font-size: 11px;
        font-family: var(--vscode-editor-font-family, ui-monospace, monospace);
      }
    `]}willUpdate(e){(e.has("pageId")||e.has("skillId")||e.has("viewKind"))&&(this.selectedSkill=this.skillId||this.userSkills[0]?.id||"",this.selectedMode=this.selectedSkill==="evolve_run"?"plan":"run",this.errorMessage="",this.confirmation=void 0,this.noteOpen=!1,this.noteText="")}get userSkills(){return this.skills.filter(e=>!Ie(e.id))}get activeSkillObj(){return this.skills.find(e=>e.id===this.selectedSkill)}prefillSkill(e,t="run"){this.selectedSkill=e.trim()||this.skillId,this.selectedMode=t,this.errorMessage="",this.confirmation=void 0,this.updateComplete.then(()=>{let i=this.renderRoot.querySelector('button[data-action="rail-run"]');(this.renderRoot.querySelector('select[data-field="skill"]')??i)?.focus()})}async submit(){if(!this.transport?.captureEvent){this.errorMessage="This transport does not support triggering runs.";return}let e=this.selectedSkill.trim();if(!e){this.errorMessage="Choose a skill to run.";return}let t=te(this.activeSkillObj,this.targetSelection,this.runtimes);if(t.ctaMode==="disabled"){this.errorMessage=t.detail||t.summary;return}this.submitting=!0,this.errorMessage="",this.confirmation=void 0;try{let i=ot({skill:e,...this.viewKind==="page"&&this.pageId?{pageId:this.pageId}:{},mode:this.selectedMode,...this.targetSelection.harness?{harness:this.targetSelection.harness}:{},...this.targetSelection.model?{model:this.targetSelection.model}:{},...this.targetSelection.thinking?{thinking:this.targetSelection.thinking}:{},...this.targetSelection.runnerId?{runnerId:this.targetSelection.runnerId}:{},...t.pinnedRunnerLabel?{runnerLabel:t.pinnedRunnerLabel}:{},...this.noteText.trim()?{body:this.noteText.trim()}:{}}),s=await this.transport.captureEvent(i);this.confirmation={eventId:s.event_id,...s.run_id?{runId:s.run_id}:{}},this.noteText="",this.noteOpen=!1,this.dispatchEvent(new CustomEvent("escurel-rail-triggered",{detail:{eventId:s.event_id,...s.run_id?{runId:s.run_id}:{},skill:e,mode:this.selectedMode},bubbles:!0,composed:!0}))}catch(i){this.errorMessage=i instanceof Error?i.message:String(i)}finally{this.submitting=!1}}renderRunSection(){if(this.viewKind!=="page"&&this.viewKind!=="skill")return c;let e=te(this.activeSkillObj,this.targetSelection,this.runtimes),t=this.followUpActions,i=this.userSkills,s=t.some(d=>d.skill===this.selectedSkill)||i.some(d=>d.id===this.selectedSkill),a=this.submitting?o`<span class="escurel-spinner" aria-hidden="true"></span>Queuing…`:e.ctaMode==="queue"?this.selectedMode==="plan"?"Queue Plan":"Queue":this.selectedMode==="plan"?"Make Plan":"Run";return o`
      <section class="rail-section" aria-label="Run skill">
        <div class="run-grid">
          <label for="rail-skill">Skill</label>
          <select
            id="rail-skill"
            data-field="skill"
            aria-label="Skill"
            .value=${this.selectedSkill}
            @change=${d=>{let l=d.target.value;this.selectedSkill=l,l==="evolve_run"&&(this.selectedMode="plan")}}
          >
            ${!s&&this.selectedSkill?o`<option value=${this.selectedSkill} ?selected=${!0}>
                  ${this.selectedSkill}
                </option>`:c}
            ${t.length?o`<optgroup label="Follow-ups">
                  ${t.map(d=>o`<option
                      value=${d.skill}
                      ?selected=${d.skill===this.selectedSkill}
                    >
                      ${d.label}
                    </option>`)}
                </optgroup>`:c}
            ${t.length?o`<optgroup label="Skills">
                  ${i.map(d=>o`<option value=${d.id} ?selected=${d.id===this.selectedSkill}>
                      ${d.title??d.id}
                    </option>`)}
                </optgroup>`:i.map(d=>o`<option value=${d.id} ?selected=${d.id===this.selectedSkill}>
                    ${d.title??d.id}
                  </option>`)}
          </select>

          <label>Mode</label>
          <div class="segmented" role="group" aria-label="Run mode">
            <button
              type="button"
              data-mode="run"
              aria-pressed=${this.selectedMode==="run"?"true":"false"}
              @click=${()=>{this.selectedMode="run"}}
            >
              Run
            </button>
            <button
              type="button"
              data-mode="plan"
              aria-pressed=${this.selectedMode==="plan"?"true":"false"}
              @click=${()=>{this.selectedMode="plan"}}
            >
              Plan
            </button>
          </div>
        </div>

        <escurel-run-target
          .skill=${this.activeSkillObj}
          .runtimes=${this.runtimes}
          .selection=${this.targetSelection}
          @escurel-target-change=${d=>{this.targetSelection=d.detail.selection}}
        ></escurel-run-target>

        ${this.noteOpen?o`<textarea
              class="note-input"
              data-field="note"
              aria-label="Run instructions or note"
              placeholder="Add instructions or context…"
              .value=${this.noteText}
              @input=${d=>{this.noteText=d.target.value}}
            ></textarea>`:o`<button
              type="button"
              class="note-toggle"
              data-action="toggle-note"
              @click=${()=>{this.noteOpen=!0}}
            >
              + Add note…
            </button>`}

        <button
          type="button"
          class=${`run-cta${e.ctaMode==="queue"?"":" primary"}`}
          data-action="rail-run"
          ?disabled=${this.submitting||!this.selectedSkill||e.ctaMode==="disabled"}
          @click=${()=>void this.submit()}
        >
          ${a}
        </button>

        ${this.errorMessage?o`<div class="rail-banner error" role="alert">${this.errorMessage}</div>`:c}

        ${this.confirmation?o`<div class="rail-banner ok" role="status">
              <span>Queued</span>
              <button
                type="button"
                class="link-btn"
                data-action="open-queued-run"
                @click=${()=>this.dispatchEvent(new CustomEvent("escurel-open-run",{detail:{eventId:this.confirmation.eventId,...this.confirmation.runId?{runId:this.confirmation.runId}:{},skill:this.selectedSkill,...this.pageId?{pageId:this.pageId}:{}},bubbles:!0,composed:!0}))}
              >
                Open run →
              </button>
            </div>`:c}
      </section>
    `}renderRecentRunsSection(){if(!this.recentRuns.length)return c;let e=this.recentRuns.slice(0,5);return o`
      <section class="rail-section" aria-label="Recent runs">
        <div class="section-head">
          <h3 class="section-title">RECENT RUNS</h3>
          ${this.canShowRuns&&this.pageId?o`<button
                type="button"
                class="link-btn"
                data-action="show-all-runs"
                @click=${()=>this.dispatchEvent(new CustomEvent("escurel-rail-show-runs",{detail:{pageId:this.pageId},bubbles:!0,composed:!0}))}
              >
                All →
              </button>`:c}
        </div>
        <ul class="flat-list">
          ${e.map(t=>{let i=wd(t),s=kd(t.at);return o`<li>
              <button
                type="button"
                class="run-row"
                data-run-id=${t.runId}
                title=${`${t.title} (${t.runId})`}
                @click=${()=>this.dispatchEvent(new CustomEvent("escurel-rail-open-run",{detail:{runId:t.runId},bubbles:!0,composed:!0}))}
              >
                <span class=${`run-dot ${i.tone}`} aria-hidden="true">●</span>
                <span class="run-status">${i.label}</span>
                <span class="run-harness">${t.harness??t.shortId}</span>
                ${s?o`<span class="run-age">${s}</span>`:c}
                <span class="run-arrow" aria-hidden="true">→</span>
              </button>
            </li>`})}
        </ul>
      </section>
    `}renderLinksSection(){return this.links.length?o`
      <section class="rail-section" aria-label="Links">
        <h3 class="section-title">LINKS</h3>
        <ul class="flat-list">
          ${this.links.map(e=>o`<li>
              <button
                type="button"
                class="edge-link"
                title=${e.edge.page_id}
                @click=${()=>this.dispatchEvent(new CustomEvent("escurel-rail-open-edge",{detail:{edge:e.edge},bubbles:!0,composed:!0}))}
              >
                <span class="edge-dir" aria-hidden="true"
                  >${e.direction==="inbound"?"\u2190":"\u2192"}</span
                >
                <span class="edge-title">${e.title}</span>
              </button>
            </li>`)}
        </ul>
      </section>
    `:c}renderAboutSection(){return!this.aboutRows.length&&!this.technicalRows.length?c:o`
      <section class="rail-section" aria-label="About">
        <div class="section-head">
          <h3 class="section-title">ABOUT</h3>
          ${!this.recentRuns.length&&this.canShowRuns&&this.pageId?o`<button
                type="button"
                class="link-btn"
                data-action="show-all-runs"
                @click=${()=>this.dispatchEvent(new CustomEvent("escurel-rail-show-runs",{detail:{pageId:this.pageId},bubbles:!0,composed:!0}))}
              >
                Runs →
              </button>`:c}
        </div>
        ${this.aboutRows.length?o`<dl class="about-dl">
              ${this.aboutRows.map(e=>o`<dt>${e.label}</dt><dd>${e.value}</dd>`)}
            </dl>`:c}
        ${this.technicalRows.length?o`<details class="tech-meta">
              <summary>Technical</summary>
              <dl class="about-dl">
                ${this.technicalRows.map(e=>o`<dt>${e.label}</dt><dd>${e.value}</dd>`)}
              </dl>
            </details>`:c}
      </section>
    `}render(){let e=this.viewKind==="page"||this.viewKind==="skill";return o`
      <div class="rail-header">
        <span class="section-title">${e?"RUN":"INFO"}</span>
        <button
          type="button"
          class="close-btn"
          data-action="close-context"
          aria-label="Close rail"
          title="Close rail"
          @click=${()=>this.dispatchEvent(new CustomEvent("escurel-rail-close",{bubbles:!0,composed:!0}))}
        >
          ×
        </button>
      </div>
      ${this.renderRunSection()}
      ${this.renderRecentRunsSection()}
      ${this.renderLinksSection()}
      ${this.renderAboutSection()}
    `}};g([k({attribute:!1})],U.prototype,"transport",2),g([k({type:String})],U.prototype,"viewKind",2),g([k({type:String})],U.prototype,"pageId",2),g([k({type:String})],U.prototype,"skillId",2),g([k({attribute:!1})],U.prototype,"skills",2),g([k({attribute:!1})],U.prototype,"runtimes",2),g([k({attribute:!1})],U.prototype,"followUpActions",2),g([k({attribute:!1})],U.prototype,"recentRuns",2),g([k({attribute:!1})],U.prototype,"links",2),g([k({attribute:!1})],U.prototype,"aboutRows",2),g([k({attribute:!1})],U.prototype,"technicalRows",2),g([k({type:Boolean})],U.prototype,"canShowRuns",2),g([k({type:Boolean})],U.prototype,"canOpenRun",2),g([m()],U.prototype,"selectedSkill",2),g([m()],U.prototype,"selectedMode",2),g([m()],U.prototype,"targetSelection",2),g([m()],U.prototype,"noteOpen",2),g([m()],U.prototype,"noteText",2),g([m()],U.prototype,"submitting",2),g([m()],U.prototype,"errorMessage",2),g([m()],U.prototype,"confirmation",2);customElements.get("escurel-run-rail")||customElements.define("escurel-run-rail",U);var as="escurel:explorer-rail-open",$d=1040,ln=()=>Y`<svg viewBox="0 0 16 16" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <rect x="2" y="2.5" width="12" height="11" rx="1.6" />
  <line x1="10.2" y1="2.5" x2="10.2" y2="13.5" />
</svg>`,D=class extends P{constructor(){super(...arguments);this.hostCapabilities=[];this.showDraftsInSidebar=!1;this.skills=[];this.instancesBySkill={};this.expandedSkills={};this.loadedSkills={};this.loadingSkills={};this.drafts=[];this.canListDrafts=!1;this.canDeletePage=!0;this.deleting=!1;this.searchQuery="";this.searchHits=[];this.searching=!1;this.activeView={kind:"home"};this.recentRuns=[];this.contextOpen=!1;this.isWideViewport=!1;this.rawMode=!1;this.rawContent="";this.saving=!1;this.loadingPage=!1;this.statusMessage="";this.errorMessage="";this.loaded=!1;this.runtimes=[];this.loadGeneration=0;this.bootstrapGeneration=0;this.searchGeneration=0;this.rawBaseline="";this.deciding=!1;this.confirmDiscard=!1;this.diffError="";this.draftTab="changes";this.failedSkills=new Set;this.draftsFailed=!1;this.onWindowKeydown=e=>{e.key==="Escape"&&(this.closeOverflowMenus(),!this.isWideViewport&&this.contextOpen&&(this.contextOpen=!1))}}static{this.properties={transport:{attribute:!1},initialPageId:{type:String},initialSkillId:{type:String},initialDraftId:{type:String},hostCapabilities:{attribute:!1},showDraftsInSidebar:{type:Boolean}}}get activePageId(){return this.activeView.kind==="page"?this.activeView.pageId:void 0}static{this.styles=[B,ze,ie,M`
      :host {
        display: block;
        position: relative;
        container-type: inline-size;
        height: 100%;
        min-height: 480px;
        box-sizing: border-box;
        background: var(--vscode-editor-background, #FFFFFF);
        color: var(--vscode-foreground, #0F172A);
      }
      .shell {
        display: grid;
        position: relative;
        grid-template-columns: 244px minmax(0, 1fr);
        height: 100%;
        min-height: 480px;
      }
      .shell.context-open {
        grid-template-columns: 244px minmax(0, 1fr) 272px;
      }
      .pane-catalogue {
        border-right: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #F8FAFC);
        padding: 12px;
        overflow: auto;
        display: flex;
        flex-direction: column;
        gap: 12px;
      }
      .pane-document {
        overflow: auto;
        min-width: 0;
        display: flex;
        flex-direction: column;
      }
      .doc-measure {
        width: 100%;
        max-width: 960px;
        margin-inline: auto;
        box-sizing: border-box;
      }
      .pane-context {
        display: none;
        border-left: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #F8FAFC);
        padding: 0;
        overflow: auto;
        min-width: 0;
        overflow-wrap: anywhere;
        flex-direction: column;
      }
      .shell.context-open .pane-context {
        display: flex;
      }
      .pane-context escurel-run-rail {
        flex: 1 0 auto;
      }
      .draft-item .tag {
        flex-shrink: 0;
        font-size: 0.72em;
        padding: 0 6px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        color: var(--escurel-muted);
      }
      .context-toggle {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        white-space: nowrap;
        flex-shrink: 0;
        width: 28px;
        height: 26px;
        padding: 0;
        border-radius: 6px;
        border: 1px solid transparent;
        background: transparent;
        color: var(--escurel-muted);
      }
      .context-toggle:hover {
        background: var(--vscode-list-hoverBackground, #F1F5F9);
        color: var(--vscode-foreground, #0F172A);
      }
      .context-toggle[aria-expanded='true'] {
        background: color-mix(in srgb, var(--vscode-focusBorder, #0B4F4A) 10%, transparent);
        border-color: color-mix(in srgb, var(--vscode-focusBorder, #0B4F4A) 28%, transparent);
        color: var(--vscode-focusBorder, #0B4F4A);
      }
      .doc-segmented {
        display: inline-flex;
        padding: 2px;
        border-radius: 7px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #F8FAFC);
        flex-shrink: 0;
      }
      .doc-segmented button {
        border: 1px solid transparent;
        border-radius: 5px;
        background: transparent;
        color: var(--escurel-muted);
        padding: 2px 9px;
        font-size: 12px;
        font-weight: 500;
        line-height: 1.4;
      }
      .doc-segmented button[aria-pressed='true'] {
        background: var(--vscode-editor-background, #FFFFFF);
        border-color: var(--escurel-border);
        color: var(--vscode-foreground, #0F172A);
        font-weight: 600;
        box-shadow: 0 1px 2px color-mix(in srgb, #0F172A 6%, transparent);
      }
      details.doc-overflow {
        position: relative;
        flex-shrink: 0;
      }
      details.doc-overflow > summary {
        list-style: none;
        cursor: pointer;
        width: 28px;
        height: 26px;
        border-radius: 6px;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        color: var(--escurel-muted);
        font-size: 15px;
        line-height: 1;
        user-select: none;
      }
      details.doc-overflow > summary::-webkit-details-marker {
        display: none;
      }
      details.doc-overflow > summary:hover,
      details.doc-overflow[open] > summary {
        background: var(--vscode-list-hoverBackground, #F1F5F9);
        color: var(--vscode-foreground, #0F172A);
      }
      .doc-overflow-menu {
        position: absolute;
        top: calc(100% + 4px);
        right: 0;
        z-index: 30;
        min-width: 156px;
        padding: 4px;
        border-radius: 8px;
        border: 1px solid var(--vscode-menu-border, var(--escurel-border));
        background: var(--vscode-menu-background, #FFFFFF);
        box-shadow: 0 8px 24px rgba(15, 23, 42, 0.14);
        display: flex;
        flex-direction: column;
        gap: 2px;
      }
      .doc-overflow-menu button {
        width: 100%;
        text-align: left;
        border: none;
        border-radius: 5px;
        padding: 5px 9px;
        font-size: 12.5px;
        background: transparent;
        color: var(--vscode-menu-foreground, #0F172A);
      }
      .doc-overflow-menu button:hover:not(:disabled) {
        background: var(--vscode-menu-selectionBackground, #F1F5F9);
      }
      .doc-overflow-menu button.danger {
        color: var(--vscode-errorForeground, #B91C1C);
      }
      .doc-overflow-menu button.danger:hover:not(:disabled) {
        background: color-mix(in srgb, var(--vscode-errorForeground, #B91C1C) 9%, transparent);
      }
      .wikilink-chip {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        padding: 1px 7px;
        margin: 1px 4px 1px 0;
        border-radius: 999px;
        border: 1px solid #99D5CE;
        background: #E6F4F1;
        color: #0B4F4A;
        font: inherit;
        font-size: 0.88em;
        font-weight: 500;
        cursor: pointer;
      }
      .wikilink-chip:hover {
        background: #D1ECE7;
      }
      .drafts-section.is-urgent {
        padding-bottom: 10px;
        border-bottom: 1px solid var(--escurel-border);
      }
      .drafts-section.is-urgent .count-badge {
        background: #FEF3C7;
        color: #92400E;
        border-color: #FCD34D;
        font-weight: 700;
      }
      @container (max-width: 1039px) {
        .shell,
        .shell.context-open {
          grid-template-columns: 220px minmax(0, 1fr);
        }
        .shell.context-open .pane-context {
          position: absolute;
          top: 0;
          right: 0;
          bottom: 0;
          width: min(300px, 85%);
          z-index: 20;
          box-shadow: -8px 0 24px rgba(15, 23, 42, 0.14);
        }
      }
      .brand-row {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }
      .home-btn {
        font-weight: 600;
        padding: 2px 4px;
        border: none;
        text-align: left;
      }
      .search-input {
        width: 100%;
        box-sizing: border-box;
        padding: 6px 8px;
        font: inherit;
        color: var(--vscode-input-foreground, #0F172A);
        background: var(--vscode-input-background, #FFFFFF);
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        border-radius: 4px;
      }
      .section-heading {
        font-size: 0.78em;
        font-weight: 600;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        color: var(--escurel-muted);
        margin: 0 0 6px;
        display: flex;
        align-items: center;
        justify-content: space-between;
      }
      ul.list {
        list-style: none;
        margin: 0;
        padding: 0;
      }
      .skill-group {
        margin-bottom: 2px;
      }
      .skill-row,
      .instance-row,
      .search-hit,
      .edge-link {
        width: 100%;
        text-align: left;
        border: none;
        border-radius: 6px;
        padding: 4px 8px;
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
        min-width: 0;
        box-sizing: border-box;
      }
      .skill-row {
        min-height: 28px;
        font-weight: 540;
      }
      .skill-label {
        display: flex;
        align-items: center;
        gap: 6px;
        min-width: 0;
        flex: 1;
      }
      .skill-chevron {
        width: 10px;
        flex-shrink: 0;
        color: var(--escurel-muted);
        text-align: center;
      }
      .row-ellipsis {
        display: block;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        min-width: 0;
      }
      .instance-row {
        min-height: 28px;
        font-size: 0.92em;
        color: var(--vscode-foreground, #0F172A);
      }
      .instance-row .row-ellipsis {
        width: 100%;
      }
      .loading-row {
        padding: 4px 8px;
        font-size: 0.9em;
      }
      .draft-item {
        width: 100%;
        text-align: left;
        border: 1px solid var(--escurel-border);
        border-radius: 7px;
        padding: 8px 10px;
        display: flex;
        flex-direction: column;
        align-items: stretch;
        gap: 4px;
        background: var(--vscode-editor-background, #FFFFFF);
        min-width: 0;
        box-sizing: border-box;
      }
      .draft-item-meta {
        display: flex;
        align-items: center;
        gap: 6px;
        min-width: 0;
      }
      .draft-item-title {
        display: -webkit-box;
        -webkit-line-clamp: 2;
        -webkit-box-orient: vertical;
        overflow: hidden;
        line-height: 1.32;
        font-weight: 600;
        font-size: 0.92em;
        text-wrap: balance;
      }
      .skill-row:hover,
      .instance-row:hover,
      .draft-item:hover,
      .search-hit:hover,
      .edge-link:hover {
        background: var(--vscode-list-hoverBackground, #F1F5F9);
      }
      .active {
        background: color-mix(in srgb, #0B6B63 12%, transparent);
        color: #084C46;
        font-weight: 600;
      }
      .draft-item.active {
        border-color: #99D5CE;
      }
      .instance-list {
        margin: 2px 0 6px 12px;
        padding-left: 10px;
        border-left: 1px solid var(--escurel-border);
        display: flex;
        flex-direction: column;
        gap: 1px;
      }
      .search-hit {
        flex-direction: column;
        align-items: flex-start;
        gap: 2px;
        margin-bottom: 4px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-editor-background, #FFFFFF);
      }
      .hit-title {
        font-weight: 600;
      }
      .hit-snippet {
        font-size: 0.85em;
        color: var(--escurel-muted);
      }
      .count-badge {
        flex-shrink: 0;
        font-variant-numeric: tabular-nums;
        font-size: 0.8em;
        padding: 0 6px;
        border-radius: 999px;
        background: var(--vscode-badge-background, #E2E8F0);
        color: var(--vscode-badge-foreground, #0F172A);
      }
      .doc-toolbar {
        display: flex;
        align-items: center;
        justify-content: space-between;
        flex-wrap: nowrap;
        gap: 8px;
        height: 38px;
        min-height: 38px;
        padding: 0 14px;
        border-bottom: 1px solid var(--escurel-border);
        background: var(--vscode-editor-background, #FFFFFF);
        box-sizing: border-box;
        flex-shrink: 0;
      }
      .doc-path {
        flex: 1 1 120px;
        min-width: 120px;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        font-size: 12.5px;
      }
      .toolbar-actions {
        display: flex;
        align-items: center;
        gap: 6px;
        flex-shrink: 0;
      }
      .toolbar-actions button {
        white-space: nowrap;
        flex-shrink: 0;
      }
      .save-raw {
        height: 26px;
        padding: 0 10px;
        border-radius: 6px;
        font-size: 12px;
        font-weight: 600;
      }
      .system-skills {
        margin-top: 8px;
        border-top: 1px solid var(--escurel-border);
        padding-top: 6px;
      }
      .system-skills > summary {
        cursor: pointer;
        font-size: 0.82em;
        color: var(--escurel-muted);
        padding: 3px 4px;
        user-select: none;
      }
      .item-stack {
        display: flex;
        flex-direction: column;
        align-items: flex-start;
        min-width: 0;
        gap: 1px;
      }
      .item-title {
        display: block;
        max-width: 100%;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        font-weight: 500;
      }
      .edge-link .item-title {
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
        display: block;
        max-width: 100%;
      }
      .item-sub {
        font-size: 0.76em;
        color: var(--escurel-muted);
        max-width: 100%;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .draft-hero {
        margin: 16px 20px 12px;
        padding: 16px 18px;
        border: 1px solid var(--escurel-border);
        border-left: 4px solid #0B4F4A;
        border-radius: 8px;
        background: var(--vscode-sideBar-background, #F8FAFC);
        display: flex;
        flex-direction: column;
        gap: 10px;
      }
      .draft-hero.is-conflict {
        border-left-color: #B45309;
      }
      .draft-hero.is-create {
        border-left-color: #15803D;
      }
      .draft-hero-top {
        display: flex;
        align-items: flex-start;
        justify-content: space-between;
        gap: 14px;
        flex-wrap: wrap;
      }
      .draft-hero-main {
        flex: 1 1 280px;
        min-width: 0;
        display: flex;
        flex-direction: column;
        gap: 4px;
      }
      .draft-verdict-row {
        display: flex;
        align-items: center;
        gap: 8px;
        flex-wrap: wrap;
      }
      .draft-verdict-pill {
        display: inline-flex;
        align-items: center;
        font-size: 0.76em;
        font-weight: 700;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        padding: 2px 8px;
        border-radius: 999px;
        background: #E6F4F1;
        color: #0B4F4A;
        border: 1px solid #99D5CE;
      }
      .draft-verdict-pill.is-create {
        background: #DCFCE7;
        color: #166534;
        border-color: #86EFAC;
      }
      .draft-verdict-pill.is-conflict {
        background: #FEF3C7;
        color: #92400E;
        border-color: #FCD34D;
      }
      .draft-hero-title {
        margin: 0;
        font-size: 1.28em;
        line-height: 1.25;
        font-weight: 700;
      }
      .draft-impact {
        margin: 0;
        font-size: 0.94em;
        color: var(--vscode-foreground, #0F172A);
      }
      .draft-reason-callout {
        padding: 8px 12px;
        border-radius: 6px;
        background: var(--vscode-editor-background, #FFFFFF);
        border: 1px solid var(--escurel-border);
        font-size: 0.9em;
      }
      .draft-reason-label {
        font-size: 0.76em;
        font-weight: 700;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        color: var(--escurel-muted);
        margin-right: 6px;
      }
      .draft-structured-diff {
        padding: 0 20px 12px;
        display: flex;
        flex-direction: column;
        gap: 10px;
      }
      .draft-fields-grid {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
        gap: 8px;
      }
      .draft-field-card {
        padding: 8px 10px;
        border: 1px solid var(--escurel-border);
        border-radius: 6px;
        background: var(--vscode-editor-background, #FFFFFF);
        display: flex;
        flex-direction: column;
        gap: 3px;
        min-width: 0;
      }
      .draft-field-card.changed {
        border-color: #FCD34D;
        background: #FFFBEB;
      }
      .draft-field-card.added {
        border-color: #86EFAC;
        background: #F0FDF4;
      }
      .draft-field-card.removed {
        border-color: #FCA5A5;
        background: #FEF2F2;
      }
      .draft-field-label {
        font-size: 0.76em;
        font-weight: 600;
        color: var(--escurel-muted);
      }
      .draft-field-value {
        font-size: 0.9em;
        overflow-wrap: anywhere;
      }
      .draft-field-from {
        text-decoration: line-through;
        color: #991B1B;
        margin-right: 6px;
      }
      .draft-field-to {
        font-weight: 600;
        color: #166534;
      }
      .draft-tabs {
        display: flex;
        gap: 6px;
        padding: 0 20px 10px;
        border-bottom: 1px solid var(--escurel-border);
        margin-bottom: 12px;
      }
      .draft-tab-btn {
        padding: 5px 12px;
        border-radius: 6px;
        border: 1px solid transparent;
        background: transparent;
        color: var(--escurel-muted);
        font-weight: 600;
        font-size: 0.88em;
        cursor: pointer;
      }
      .draft-tab-btn.active {
        background: #E6F4F1;
        color: #0B4F4A;
        border-color: #99D5CE;
      }
      .draft-preview-card {
        margin: 0 20px 14px;
        padding: 14px 18px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-editor-background, #FFFFFF);
        line-height: 1.5;
      }
      .draft-preview-card h1:first-child,
      .draft-preview-card h2:first-child,
      .draft-preview-card h3:first-child {
        margin-top: 0;
      }
      .draft-tech-meta {
        margin: 0 0 8px;
        font-size: 0.84em;
        color: var(--escurel-muted);
        display: grid;
        grid-template-columns: max-content 1fr;
        gap: 3px 12px;
      }
      .draft-tech-meta dt {
        font-weight: 600;
      }
      .draft-tech-meta dd {
        margin: 0;
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
        overflow-wrap: anywhere;
      }
      .diff-badge {
        font-size: 0.84em;
        font-weight: 600;
        padding: 6px 10px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
      }
      .diff-badge.new {
        color: #166534;
        background: #F0FDF4;
        border-color: #86EFAC;
      }
      .diff-badge.warn {
        color: #92400E;
        background: #FFFBEB;
        border-color: #FCD34D;
      }
      .diff-block-card {
        border: 1px solid var(--escurel-border);
        border-radius: 6px;
        padding: 10px 12px;
        background: var(--vscode-editor-background, #FFFFFF);
      }
      .diff-block-head {
        display: flex;
        align-items: center;
        gap: 8px;
        font-size: 0.82em;
        font-weight: 600;
        color: var(--escurel-muted);
        margin-bottom: 6px;
      }
      .diff-kind-pill {
        font-size: 0.85em;
        padding: 1px 7px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        color: var(--vscode-foreground, #0F172A);
        background: var(--vscode-sideBar-background, #F8FAFC);
      }
      .diff-kind-pill.insert {
        color: #166534;
        border-color: #86EFAC;
        background: #F0FDF4;
      }
      .diff-kind-pill.delete {
        color: #991B1B;
        border-color: #FCA5A5;
        background: #FEF2F2;
      }
      .diff-kind-pill.replace {
        color: #92400E;
        border-color: #FCD34D;
        background: #FFFBEB;
      }
      .diff-block-body {
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        font-size: 0.92em;
        line-height: 1.45;
      }
      .raw-draft-details > summary {
        cursor: pointer;
        font-size: 0.82em;
        font-weight: 600;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        color: var(--escurel-muted);
        margin-bottom: 6px;
      }
      .raw-wrap {
        padding: 16px;
        display: flex;
        flex-direction: column;
        gap: 10px;
        flex: 1;
      }
      .raw-editor {
        width: 100%;
        min-height: 360px;
        flex: 1;
        box-sizing: border-box;
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
        font-size: 0.95em;
        color: var(--vscode-input-foreground, #0F172A);
        background: var(--vscode-input-background, #FFFFFF);
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        border-radius: 4px;
        padding: 10px;
      }
      .banner {
        margin: 8px 16px 0;
        padding: 6px 10px;
        border-radius: 4px;
        font-size: 0.9em;
        border: 1px solid var(--escurel-border);
      }
      .banner.error {
        border-color: var(--vscode-errorForeground, #B91C1C);
        color: var(--vscode-errorForeground, #B91C1C);
      }
      .draft-diff {
        padding: 0 20px 20px;
      }
      .draft-diff pre {
        margin: 0;
        padding: 10px;
        border-radius: 4px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-textCodeBlock-background, #F8FAFC);
        overflow: auto;
        white-space: pre-wrap;
      }
      .loading-note {
        padding: 16px;
      }
      .confirm-wrap {
        padding: 8px 16px;
      }
      .page-draft-banner {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        margin: 8px 16px 0;
        padding: 7px 12px;
        border-radius: 7px;
        border: 1px solid #fcd34d;
        background: #fffbeb;
        color: #92400e;
        font-size: 0.88em;
      }
      .page-draft-banner button {
        border: 1px solid #f59e0b;
        background: #ffffff;
        color: #92400e;
        font-weight: 600;
        font-size: 0.9em;
        padding: 3px 10px;
        border-radius: 6px;
        cursor: pointer;
      }
      .page-draft-banner button:hover {
        background: #fef3c7;
      }
      .connections-section {
        margin: 12px 16px 24px;
        padding: 14px 16px;
        border: 1px solid var(--escurel-border);
        border-radius: 10px;
        background: var(--vscode-sideBar-background, #f8fafc);
        display: flex;
        flex-direction: column;
        gap: 10px;
      }
      .connections-groups {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
        gap: 10px;
      }
      .connection-group {
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-editor-background, #ffffff);
        padding: 8px 10px;
        display: flex;
        flex-direction: column;
        gap: 6px;
      }
      .connection-group-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
        font-size: 0.8em;
        font-weight: 700;
        text-transform: uppercase;
        letter-spacing: 0.03em;
        color: var(--escurel-muted);
      }
      .connection-link {
        width: 100%;
        text-align: left;
        border: none;
        border-radius: 6px;
        padding: 4px 6px;
        background: transparent;
        color: var(--vscode-foreground, #0f172a);
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
        font-size: 0.88em;
        cursor: pointer;
      }
      .connection-link:hover {
        background: var(--vscode-list-hoverBackground, #f1f5f9);
      }
      .connection-dir {
        font-size: 0.74em;
        color: var(--escurel-muted);
        flex-shrink: 0;
      }
    `]}connectedCallback(){super.connectedCallback(),window.addEventListener("keydown",this.onWindowKeydown),this.updateViewportWidth(this.clientWidth),typeof ResizeObserver<"u"&&(this.resizeObserver=new ResizeObserver(e=>{let t=e[0]?.contentRect?.width??this.clientWidth;this.updateViewportWidth(t)}),this.resizeObserver.observe(this))}disconnectedCallback(){window.removeEventListener("keydown",this.onWindowKeydown),this.resizeObserver?.disconnect(),this.resizeObserver=void 0,super.disconnectedCallback()}readRailPref(){try{let e=window.localStorage?.getItem(as);if(e==="true")return!0;if(e==="false")return!1}catch{}}writeRailPref(e){try{window.localStorage?.setItem(as,String(e))}catch{}}updateViewportWidth(e){if(e<=0)return;let t=e>=$d;t!==this.isWideViewport&&(this.isWideViewport=t,this.syncRailForView(this.activeView))}syncRailForView(e){this.isWideViewport?e.kind==="page"||e.kind==="skill"?this.contextOpen=this.readRailPref()??!0:this.contextOpen=!1:this.contextOpen=!1}toggleContextRail(){let e=!this.contextOpen;this.contextOpen=e,this.isWideViewport&&(this.activeView.kind==="page"||this.activeView.kind==="skill")&&this.writeRailPref(e)}closeContextRail(){this.contextOpen=!1,this.isWideViewport&&(this.activeView.kind==="page"||this.activeView.kind==="skill")&&this.writeRailPref(!1)}closeOverflowMenus(){for(let e of Array.from(this.renderRoot.querySelectorAll("details.doc-overflow[open]")))e.open=!1}onShellClick(e){let t=e.composedPath();t.some(s=>s instanceof HTMLElement&&s.classList?.contains("doc-overflow"))||this.closeOverflowMenus(),!this.isWideViewport&&this.contextOpen&&(t.some(a=>a instanceof HTMLElement&&(a.classList?.contains("pane-context")||a.dataset?.action==="toggle-context"))||(this.contextOpen=!1))}get hasUnsavedRaw(){return this.rawMode&&this.rawContent!==this.rawBaseline}navigate(e){return this.activeView=e,this.confirmDeletePageId=void 0,this.rawMode=!1,this.rawContent="",this.rawBaseline="",this.activePage=void 0,this.activePageModel=void 0,this.neighbours=void 0,this.recentRuns=[],this.activeDraft=void 0,this.activeDraftDiff=void 0,this.diffError="",this.confirmDiscard=!1,this.errorMessage="",this.statusMessage="",this.syncRailForView(e),++this.loadGeneration}reportError(e){this.errorMessage=e}showPage(e,t){let i=e.page?.skill??t.split("/")[1]??"",s=this.skills.find(a=>a.id===i)??_d(i);this.activePage=e,this.activePageModel=Ri(e,s),this.rawContent=e.content??e.body??"",this.rawBaseline=this.rawContent}async refreshLive(){if(!this.transport||this.hasUnsavedRaw||this.saving||this.deciding)return;await this.bootstrap({preserveView:!0});let e=this.activeView;if(e.kind!=="page"||!this.activePage)return;let t=this.loadGeneration,i=await this.transport.expand(e.pageId,!0,!0).catch(()=>{});!i||t!==this.loadGeneration||this.hasUnsavedRaw||this.saving||i.content_sha256!==this.activePage?.content_sha256&&this.showPage(i,e.pageId)}updated(e){e.has("transport")&&this.transport&&this.transport!==this.lastTransport&&(this.lastTransport=this.transport,this.bootstrap())}emitCountsChanged(){this.dispatchEvent(new CustomEvent("escurel-counts-changed",{detail:{drafts:this.drafts.length},bubbles:!0,composed:!0}))}async bootstrap(e={}){let t=this.transport;if(!t)return;let i=++this.bootstrapGeneration;e.preserveView||(this.errorMessage="");try{let[s,a,d]=await Promise.all([t.listTools().catch(()=>[]),t.listSkills(),t.listRuntimes?t.listRuntimes().catch(()=>({runtimes:[]})):Promise.resolve({runtimes:[]})]);if(i!==this.bootstrapGeneration)return;this.skills=a,this.runtimes=d.runtimes??[],this.canListDrafts=s.includes("list_drafts"),this.canDeletePage=s.length===0||s.includes("delete_page");let l=new Set,p=a.filter(f=>!this.isDataFeedSkill(f)),h=await Promise.all(p.map(async f=>{try{let x=await t.listInstances(f.id);return[f.id,x.instances]}catch{return l.add(f.id),[f.id,[]]}})),u=!1,v=this.canListDrafts?await t.listDrafts().catch(()=>(u=!0,[])):[];if(i!==this.bootstrapGeneration)return;this.instancesBySkill=Object.fromEntries(h),this.loadedSkills=Object.fromEntries(p.map(f=>[f.id,!0])),this.failedSkills=l,this.drafts=v,this.draftsFailed=u,this.canListDrafts&&!u&&this.emitCountsChanged(),this.loaded=!0,e.preserveView||(this.initialPageId?await this.openPage(this.initialPageId):this.initialSkillId?this.openSkill(this.initialSkillId):this.initialDraftId&&await this.openDraft(this.initialDraftId))}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}}isDataFeedSkill(e){return!Ie(e.id)&&e.role==="helper"&&e.backend?.kind==="sql_view"}get userSkills(){return this.skills.filter(e=>!Ie(e.id)&&!this.isDataFeedSkill(e)).sort((e,t)=>{let i=e.role==="report"?0:1,s=t.role==="report"?0:1;return i-s})}get dataFeedSkills(){return this.skills.filter(e=>this.isDataFeedSkill(e))}get systemSkills(){return this.skills.filter(e=>Ie(e.id))}instanceLabel(e,t){let i=e.frontmatter??{};if(typeof i.title=="string"&&i.title.trim())return i.title.trim();if(typeof i.name=="string"&&i.name.trim())return i.name.trim();let s=W(e.page_id,t);return typeof i.description=="string"&&i.description.trim()?`${s} \xB7 ${i.description.trim()}`:s||(e.page_id.split("/").pop()?.replace(/\.md$/i,"")??e.page_id)}async ensureSkillInstances(e){let t=this.transport;if(!(!t||this.loadedSkills[e]||this.loadingSkills[e])){this.loadingSkills={...this.loadingSkills,[e]:!0};try{let i=await t.listInstances(e);if(this.instancesBySkill={...this.instancesBySkill,[e]:i.instances},this.loadedSkills={...this.loadedSkills,[e]:!0},this.failedSkills.has(e)){let s=new Set(this.failedSkills);s.delete(e),this.failedSkills=s}}catch{let i=new Set(this.failedSkills);i.add(e),this.failedSkills=i}finally{let{[e]:i,...s}=this.loadingSkills;this.loadingSkills=s}}}resolvePageTitle(e,t){if(t&&t.trim()&&t.trim()!==e)return t.trim();for(let s of Object.values(this.instancesBySkill)){let a=s.find(d=>d.page_id===e);if(a){let d=a.frontmatter?.title??a.frontmatter?.name;if(typeof d=="string"&&d.trim())return d.trim()}}return(e.split("/").pop()??e).replace(/\.md$/i,"")}findInstance(e,t){let i=t&&this.instancesBySkill[t]?[this.instancesBySkill[t]]:Object.values(this.instancesBySkill);for(let s of i){let a=s.find(d=>d.page_id===e||t&&W(d.page_id,t)===e);if(a)return a}}edgeTitle(e){return this.resolvePageTitle(this.findInstance(e.page_id,e.skill)?.page_id??e.page_id,e.title)}async openEdge(e){this.isWideViewport||(this.contextOpen=!1),e.skill&&!e.page_id.includes("/")?await this.openWikilink(`[[${e.skill}::${e.page_id}]]`):await this.openPage(e.page_id)}isNewPageDraft(e){return!e.base_sha256&&!this.findInstance(e.target_page_id)}async onSearchInput(e){let t=e.target.value;this.searchQuery=t;let i=++this.searchGeneration,s=t.trim();if(!s||!this.transport){this.searchHits=[],this.searching=!1;return}this.searching=!0;try{let a=await this.transport.search(s);i===this.searchGeneration&&(this.searchHits=a.hits)}catch(a){i===this.searchGeneration&&(this.errorMessage=Z(a))}finally{i===this.searchGeneration&&(this.searching=!1)}}async refreshRecentRunsForPage(e,t=this.loadGeneration){let i=this.transport;if(!i?.listEvents)return;let s=await i.listEvents({instance_page_id:e,label_skill:"escurel:run",include_system:!0,newest_first:!0,limit:20}).catch(()=>({events:[]}));t===this.loadGeneration&&(this.recentRuns=Ye(s.events??[]))}async openPage(e){let t=this.transport;if(!t)return;let i=this.navigate({kind:"page",pageId:e});this.loadingPage=!0;try{let[s,a,d]=await Promise.all([t.expand(e,!0,!0,!0),t.neighbours(e,"both").catch(()=>({page_id:e,inbound:[],outbound:[]})),t.listEvents?t.listEvents({instance_page_id:e,label_skill:"escurel:run",include_system:!0,newest_first:!0,limit:20}).catch(()=>({events:[]})):Promise.resolve({events:[]})]);if(i!==this.loadGeneration)return;this.neighbours=a,this.recentRuns=Ye(d.events??[]),this.showPage(s,e)}catch(s){i===this.loadGeneration&&(this.errorMessage=Z(s))}finally{i===this.loadGeneration&&(this.loadingPage=!1)}}openSkill(e){this.navigate({kind:"skill",skillId:e})}async openDraft(e){let t=this.transport;if(!t)return;let i=this.navigate({kind:"draft",draftId:e}),s="";try{let[a,d]=await Promise.all([t.getDraft(e),t.diffDraft?t.diffDraft(e).catch(h=>{s=Z(h)}):Promise.resolve(void 0)]);if(i!==this.loadGeneration)return;this.activeDraft=a,this.activeDraftDiff=d,this.diffError=s;let l=this.findInstance(a.target_page_id),p=l?this.resolvePageTitle(l.page_id):void 0;this.draftTab=$e(a,d,p).defaultTab}catch(a){i===this.loadGeneration&&(this.errorMessage=Z(a))}}async openWikilink(e){let t=this.transport;if(!t)return;let i=this.loadGeneration;try{let s=await t.resolve(e);if(i!==this.loadGeneration)return;s.exists&&s.page?.page_id?await this.openPage(s.page.page_id):this.errorMessage=`Unresolved wikilink: ${e}`}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}}async saveRaw(){let e=this.transport,t=this.activePage;if(!e||!t?.page?.page_id)return;let i=this.loadGeneration;this.saving=!0,this.errorMessage="",this.statusMessage="";try{let s=this.skills.find(d=>d.id===t.page?.skill),a=await e.updatePage(t.page.page_id,this.rawContent,t.content_sha256??"",s?.autonomy);if(i!==this.loadGeneration)return;if(a.held_for_review)this.rawBaseline=this.rawContent,this.statusMessage="Change held for review as a pending draft.";else{let d=await e.expand(t.page.page_id,!0,!0,!0);if(i!==this.loadGeneration)return;this.showPage(d,t.page.page_id),this.statusMessage=`Saved${a.new_version?` (${a.new_version})`:""}.`}}catch(s){i===this.loadGeneration&&(this.errorMessage=Z(s))}finally{this.saving=!1}}async decideDraft(e,t){if(!this.transport||this.deciding)return;let i=this.loadGeneration,s=cn(e);this.deciding=!0,this.decidingAction=t,this.confirmDiscard=!1,this.errorMessage="";try{if((t==="approve"?await this.transport.promoteDraft(e.draft_id):await this.transport.discardDraft(e.draft_id))?.ok===!1)throw new Error(`The draft could not be ${t==="approve"?"approved":"discarded"}.`);this.drafts=this.drafts.filter(d=>d.draft_id!==e.draft_id),this.emitCountsChanged(),i===this.loadGeneration&&this.navigate({kind:"home"}),this.statusMessage=`${t==="approve"?"Approved":"Discarded"}: ${s}`,await this.bootstrap({preserveView:!0})}catch(a){this.errorMessage=Z(a)}finally{this.deciding=!1,this.decidingAction=void 0}}toggleSkillExpanded(e){let t=!this.expandedSkills[e];this.expandedSkills={...this.expandedSkills,[e]:t},t&&this.ensureSkillInstances(e)}buildOverview(){let e=this.userSkills,t=[{id:"open",title:"Skills",tone:"neutral",headline:`${e.length} skill${e.length===1?"":"s"}`,empty:"No skills loaded yet.",items:e.slice(0,6).map(i=>({key:`skill:${i.id}`,label:i.title??i.id,detail:i.summary??i.description,tone:"neutral"}))}];return this.canListDrafts&&t.push({id:"decisions",title:"Pending Drafts",tone:this.drafts.length||this.draftsFailed?"attention":"ok",headline:this.draftsFailed?"Could not load drafts":this.drafts.length?`${this.drafts.length} waiting for review`:"All caught up",empty:this.draftsFailed?"Refresh to try again.":"No drafts waiting for review.",items:this.drafts.map(i=>({key:`draft:${i.draft_id}`,label:cn(i),detail:`${this.isNewPageDraft(i)?"New page":"Update"} \xB7 ${i.reason??i.target_page_id}`,tone:"attention"}))}),{updatedAt:new Date().toISOString(),focusOn:!1,tiles:t}}focusRailForSkill(e,t="run"){this.contextOpen=!0,this.updateComplete.then(()=>{this.renderRoot.querySelector("escurel-run-rail")?.prefillSkill(e,t)})}async copyPageId(e){this.closeOverflowMenus();try{await navigator.clipboard?.writeText(e)}catch{}this.statusMessage=`Copied page ID: ${e}`}get pageCapabilities(){return["show-raw","open-wikilink","open-page","view-skill","start-skill","refresh",...this.hostCapabilities]}askHost(e,t){he(this.hostCapabilities,e)&&this.dispatchEvent(new CustomEvent(`escurel-${e}`,{detail:t,bubbles:!0,composed:!0}))}onPageMessage(e){let t=e.detail;if(t.type==="show-runs"){let i=this.activePage?.page?.page_id;i&&this.askHost("show-runs",{pageId:i})}else if(t.type==="open-run")this.askHost("open-run",{runId:t.runId});else if(t.type==="open-thread")this.askHost("open-thread",{rootEventId:t.rootEventId});else if(t.type==="refresh")this.activeView.kind==="page"&&this.openPage(this.activeView.pageId);else if(t.type==="show-raw")this.rawMode=!0;else if(t.type==="open-wikilink")this.openWikilink(t.wikilink);else if(t.type==="open-page"||t.pageId){let i=t.pageId;i&&this.openPage(i)}else if(t.type==="view-skill"){let i=t.skill||this.activePage?.page?.skill;i&&this.openSkill(i)}else if(t.type==="start-skill"){let i=t.mode==="plan"?"plan":"run";this.focusRailForSkill(t.skill,i)}}onOverviewMessage(e){let t=e.detail;t.type==="refresh"?this.bootstrap():t.type==="open"&&t.key&&(t.key.startsWith("skill:")?this.openSkill(t.key.slice(6)):t.key.startsWith("draft:")?this.openDraft(t.key.slice(6)):t.key.startsWith("page:")&&this.openPage(t.key.slice(5)))}renderSkillItem(e){let t=this.instancesBySkill[e.id]??[],i=!!this.expandedSkills[e.id],s=this.activeView.kind==="skill"&&this.activeView.skillId===e.id,a=!!this.loadedSkills[e.id],d=!!this.loadingSkills[e.id],l=this.failedSkills.has(e.id)?"\u2014":d?"\u2026":a?String(t.length):"feed",p=e.title??e.id;return o`
      <li class="skill-group">
        <button
          class=${`skill-row ${s?"active":""}`}
          title=${p}
          @click=${()=>{this.toggleSkillExpanded(e.id),this.openSkill(e.id)}}
        >
          <span class="skill-label">
            <span class="skill-chevron" aria-hidden="true">${i?"\u25BE":"\u25B8"}</span>
            <span class="row-ellipsis">${p}</span>
          </span>
          <span class="count-badge">${l}</span>
        </button>
        ${i?o`
              <ul class="list instance-list">
                ${d&&!t.length?o`<li class="muted loading-row">Loading…</li>`:t.map(h=>{let u=this.activeView.kind==="page"&&this.activeView.pageId===h.page_id,v=this.instanceLabel(h,e.id);return o`
                        <li>
                          <button
                            class=${`instance-row ${u?"active":""}`}
                            title=${v}
                            @click=${()=>void this.openPage(h.page_id)}
                          >
                            <span class="row-ellipsis">${v}</span>
                          </button>
                        </li>
                      `})}
              </ul>
            `:c}
      </li>
    `}renderDraftFieldValue(e,t){let i=Fe(e,t);if(!i)return o`—`;let s=/\[\[([^\]]+)\]\]/g;if(!s.test(i))return o`${i}`;s.lastIndex=0;let a=[],d=0,l;for(;(l=s.exec(i))!==null;){l.index>d&&a.push(i.slice(d,l.index));let p=(l[1]??"").trim(),[h,u]=p.includes("::")?p.split("::",2):["",p],f=(h?this.instancesBySkill[h]??[]:[]).find(w=>w.page_id===u||w.page_id.endsWith(`/${u}.md`)||w.frontmatter?.id===u),y=(typeof f?.frontmatter?.title=="string"?f.frontmatter.title.trim():typeof f?.frontmatter?.name=="string"?f.frontmatter.name.trim():"")||(f?W(f.page_id):u??p);a.push(o`<button
          type="button"
          class="wikilink-chip"
          title=${p}
          @click=${()=>void(f?this.openPage(f.page_id):this.openWikilink(p))}
        >
          ${y}
        </button>`),d=l.index+l[0].length}return d<i.length&&a.push(i.slice(d)),o`${a}`}renderDraftsSection(e=!1){return!this.showDraftsInSidebar||!this.canListDrafts?c:o`
      <section class=${`drafts-section${e?" is-urgent":""}`}>
        <div class="section-heading">
          <span>Pending Drafts</span>
          <span class="count-badge">${this.draftsFailed?"\u2014":this.drafts.length}</span>
        </div>
        ${this.drafts.length?o`
              <ul class="list">
                ${this.drafts.map(t=>{let i=this.activeView.kind==="draft"&&this.activeView.draftId===t.draft_id,s=t.author==="anonymous"?"Local agent":t.author,a=cn(t),d=De(t.created_at),l=re(t.created_at);return o`
                    <li>
                      <button
                        class=${`draft-item ${i?"active":""}`}
                        title=${`${a}
${t.target_page_id}`}
                        @click=${()=>void this.openDraft(t.draft_id)}
                      >
                        <span class="draft-item-meta">
                          <span class="tag">${this.isNewPageDraft(t)?"New":"Update"}</span>
                          <span class="item-sub" title=${l}
                            >${[s,d].filter(Boolean).join(" \xB7 ")}</span
                          >
                        </span>
                        <span class="draft-item-title">${a}</span>
                      </button>
                    </li>
                  `})}
              </ul>
            `:o`<p class="muted">
              ${this.draftsFailed?"Drafts could not be loaded.":"No pending drafts."}
            </p>`}
      </section>
    `}renderCatalogue(){let e=this.userSkills,t=this.dataFeedSkills,i=this.systemSkills,s=this.activeView.kind==="skill"&&t.some(l=>l.id===this.activeView.skillId),a=this.activeView.kind==="skill"&&Ie(this.activeView.skillId),d=this.showDraftsInSidebar&&this.canListDrafts&&this.drafts.length>0;return o`
      <aside class="pane-catalogue" aria-label="Knowledge catalogue">
        <div class="brand-row">
          <button
            class="home-btn"
            @click=${()=>{this.navigate({kind:"home"})}}
          >
            Escurel Explorer
          </button>
          <span class="chip">${e.length}</span>
        </div>

        <input
          class="search-input"
          type="search"
          placeholder="Search knowledge…"
          aria-label="Search knowledge"
          .value=${this.searchQuery}
          @input=${this.onSearchInput}
        />

        ${this.searchQuery.trim()?o`
              <section>
                <div class="section-heading">
                  <span>Search results</span>
                  <span>${this.searching?"\u2026":this.searchHits.length}</span>
                </div>
                ${this.searchHits.length?this.searchHits.map(l=>o`
                        <button
                          class="search-hit"
                          @click=${()=>void this.openPage(l.page_id)}
                        >
                          <span class="hit-title">${l.slug??l.page_id}</span>
                          <span class="hit-snippet">${l.snippet}</span>
                        </button>
                      `):o`<p class="muted">No matching pages.</p>`}
              </section>
            `:c}

        ${d?this.renderDraftsSection(!0):c}

        <section>
          <div class="section-heading"><span>Skills</span></div>
          <ul class="list">
            ${e.map(l=>this.renderSkillItem(l))}
          </ul>
          ${t.length?o`
                <details class="system-skills data-feeds" ?open=${s}>
                  <summary>Data feeds (${t.length})</summary>
                  <ul class="list">
                    ${t.map(l=>this.renderSkillItem(l))}
                  </ul>
                </details>
              `:c}
          ${i.length?o`
                <details class="system-skills" ?open=${a}>
                  <summary>System skills (${i.length})</summary>
                  <ul class="list">
                    ${i.map(l=>this.renderSkillItem(l))}
                  </ul>
                </details>
              `:c}
        </section>

        ${d?c:this.renderDraftsSection(!1)}
      </aside>
    `}renderDocument(){let e=this.activeView,t=o`
      ${this.errorMessage?o`<div class="banner error" role="alert">${this.errorMessage}</div>`:c}
      ${this.statusMessage?o`<div class="banner" role="status">${this.statusMessage}</div>`:c}
    `;if(e.kind==="home")return o`
        <main class="pane-document">
          ${this.deciding?o`<div
                class="escurel-progress-bar"
                role="progressbar"
                aria-label=${this.decidingAction==="discard"?"Discarding draft\u2026":"Approving draft\u2026"}
              ></div>`:c}
          <div class="doc-measure">
            ${t}
            <escurel-overview
              .view=${this.loaded?this.buildOverview():void 0}
              .hostCapabilities=${["refresh","open"]}
              @escurel-message=${this.onOverviewMessage}
            ></escurel-overview>
          </div>
        </main>
      `;if(e.kind==="skill"){let h=this.skills.find(x=>x.id===e.skillId),u=h?Li(h,this.instancesBySkill[h.id]??[],[]):void 0,v=`markdown/skills/${e.skillId}.md`,f=this.isPageDeletable(e);return o`
        <main class="pane-document">
          <div class="doc-toolbar">
            <span class="muted doc-path" title=${v}>Skills / ${h?.title??e.skillId}</span>
            <div class="toolbar-actions">
              <details class="doc-overflow">
                <summary aria-label="More actions" title="More actions">⋯</summary>
                <div class="doc-overflow-menu" role="menu">
                  <button
                    type="button"
                    role="menuitem"
                    data-action="copy-page-id"
                    @click=${()=>void this.copyPageId(v)}
                  >
                    Copy page ID
                  </button>
                  ${f?o`<button
                        type="button"
                        role="menuitem"
                        class="danger"
                        data-action="delete-page"
                        ?disabled=${this.deleting}
                        @click=${()=>{this.closeOverflowMenus(),this.confirmDeletePageId=this.confirmDeletePageId===v?void 0:v}}
                      >
                        Delete…
                      </button>`:c}
                </div>
              </details>
              <button
                type="button"
                class="context-toggle"
                data-action="toggle-context"
                aria-expanded=${this.contextOpen?"true":"false"}
                aria-label="Toggle run and info rail"
                title="Toggle run & info rail"
                @click=${()=>this.toggleContextRail()}
              >
                ${ln()}
              </button>
            </div>
          </div>
          ${this.confirmDeletePageId===v?o`<div class="confirm-wrap">
                ${_e({message:`Delete skill "${h?.title||e.skillId}"?`,button:"Delete skill",detail:"Only skills with no remaining records can be deleted."},()=>void this.executeDeletePage(v,h?.title||e.skillId,"skill"),()=>{this.confirmDeletePageId=void 0},{busy:this.deleting,busyLabel:"Deleting\u2026"})}
              </div>`:c}
          <div class="doc-measure">
            ${t}
            <escurel-skill-page
              .model=${u}
              .hostCapabilities=${["open-page","start-skill"]}
              @escurel-message=${x=>{x.detail.type==="open-page"&&x.detail.pageId?this.openPage(x.detail.pageId):x.detail.type==="start-skill"&&x.detail.skill&&this.focusRailForSkill(x.detail.skill,x.detail.mode==="plan"?"plan":"run")}}
            ></escurel-skill-page>
          </div>
        </main>
      `}if(e.kind==="draft"){let h=this.activeDraft,u=h?this.findInstance(h.target_page_id):void 0,v=u?this.resolvePageTitle(u.page_id):void 0,f=h?$e(h,this.activeDraftDiff,v):void 0,x=!!f?.renderedBody,y=!!(f?.truncated&&!(f.isNewPage&&x)),w=this.draftTab==="changes"&&f&&(f.isNewPage||f.blockChanges.length===0)&&x?"preview":this.draftTab,b=h?.author==="anonymous"?"Local agent":h?.author??"";return o`
        <main class="pane-document">
          ${this.deciding?o`<div
                class="escurel-progress-bar"
                role="progressbar"
                aria-label=${this.decidingAction==="discard"?"Discarding draft\u2026":"Approving draft\u2026"}
              ></div>`:c}
          <div class="doc-measure">
          ${t}
          ${h&&f?o`
                <section class=${`draft-hero is-${f.verdict}`} aria-label="Approval decision">
                  <div class="draft-hero-top">
                    <div class="draft-hero-main">
                      <div class="draft-verdict-row">
                        <span class=${`draft-verdict-pill is-${f.verdict}`}>
                          ${f.verdictLabel}
                        </span>
                        <span class="muted">
                          Proposed by ${b}${h.created_at?` \xB7 ${re(h.created_at)}`:""}
                        </span>
                      </div>
                      <h1 class="draft-hero-title">${f.headline}</h1>
                      <p class="draft-impact">${f.effectSummary}</p>
                    </div>
                    <div class="toolbar-actions">
                      <button
                        type="button"
                        class="context-toggle"
                        data-action="toggle-context"
                        aria-expanded=${this.contextOpen?"true":"false"}
                        aria-label="Toggle info rail"
                        title="Toggle info rail"
                        @click=${()=>this.toggleContextRail()}
                      >
                        ${ln()}
                      </button>
                      <button
                        class="primary draft-approve"
                        ?disabled=${this.deciding}
                        @click=${()=>void this.decideDraft(h,"approve")}
                      >
                        ${this.deciding&&this.decidingAction==="approve"?o`<span class="escurel-spinner" aria-hidden="true"></span>Approving…`:f.approveLabel}
                      </button>
                      <button
                        class="draft-discard"
                        ?disabled=${this.deciding}
                        @click=${()=>{this.confirmDiscard=!0}}
                      >
                        Discard
                      </button>
                    </div>
                  </div>
                  ${f.reason?o`<div class="draft-reason-callout">
                        <span class="draft-reason-label">Why</span>
                        <span>${f.reason}</span>
                      </div>`:c}
                  ${this.confirmDiscard?_e({message:"Discard this draft?",detail:"The proposed change is dropped. The current page stays as it is.",button:"Discard draft"},()=>void this.decideDraft(h,"discard"),()=>{this.confirmDiscard=!1},{busy:this.deciding&&this.decidingAction==="discard",busyLabel:"Discarding\u2026"}):c}
                </section>
                ${this.diffError?o`<div class="banner error" role="alert">
                      Could not load the list of changes: ${this.diffError} Read the full Markdown
                      below before you decide.
                    </div>`:c}
                ${y?o`<div class="banner" role="note">
                      Preview shortened. The full proposed text is below.
                    </div>`:c}
                <div class="draft-structured-diff">
                  ${f.baseMoved?o`<div class="diff-badge warn">Target changed since draft — promotion may need a merge.</div>`:c}
                  ${f.keyFields.length?o`
                        <div class="section-heading">
                          <span>${f.isNewPage?"Key fields":"Changed fields"}</span>
                        </div>
                        <div class="draft-fields-grid">
                          ${f.keyFields.map(_=>o`
                              <div class=${`draft-field-card ${_.kind}`}>
                                <span class="draft-field-label" title=${_.key}>${_.label}</span>
                                <span class="draft-field-value">
                                  ${_.kind==="changed"?o`<span class="draft-field-from">${this.renderDraftFieldValue(_.key,_.fromText)}</span><span class="draft-field-to">→ ${this.renderDraftFieldValue(_.key,_.toText)}</span>`:_.kind==="removed"?o`<span class="draft-field-from">${this.renderDraftFieldValue(_.key,_.fromText)}</span>`:_.kind==="added"?o`<span class="draft-field-to">+ ${this.renderDraftFieldValue(_.key,_.toText)}</span>`:o`${this.renderDraftFieldValue(_.key,_.toText)}`}
                                </span>
                              </div>
                            `)}
                        </div>
                      `:c}
                  ${!f.isNewPage&&f.blockChanges.length||x?o`
                        ${!f.isNewPage&&f.blockChanges.length&&x?o`<div class="draft-tabs" role="tablist" aria-label="Draft content view">
                              <button
                                type="button"
                                role="tab"
                                aria-selected=${w==="changes"?"true":"false"}
                                class=${`draft-tab-btn${w==="changes"?" active":""}`}
                                @click=${()=>{this.draftTab="changes"}}
                              >
                                Changes (${f.blockChanges.length})
                              </button>
                              <button
                                type="button"
                                role="tab"
                                aria-selected=${w==="preview"?"true":"false"}
                                class=${`draft-tab-btn${w==="preview"?" active":""}`}
                                @click=${()=>{this.draftTab="preview"}}
                              >
                                Rendered preview
                              </button>
                            </div>`:c}
                        ${w==="changes"&&!f.isNewPage&&f.blockChanges.length?o`
                              ${f.blockChanges.map(_=>o`
                                  <div class="diff-block-card">
                                    <div class="diff-block-head">
                                      <span class=${`diff-kind-pill ${_.kind}`}>${_.kindLabel}</span>
                                      <span>${_.anchor}</span>
                                    </div>
                                    <div class="diff-block-body">${_.preview}</div>
                                  </div>
                                `)}
                            `:x?o`<div
                                class="draft-preview-card md"
                                @escurel-wikilink=${_=>void this.openWikilink(_.detail)}
                              >
                                ${G(f.renderedBody)}
                              </div>`:c}
                      `:c}
                </div>
                <div class="draft-diff">
                  <details
                    class="raw-draft-details"
                    ?open=${!this.activeDraftDiff||!f.keyFields.length&&!f.blockChanges.length&&!x||y}
                  >
                    <summary>Raw proposed Markdown &amp; technical details</summary>
                    <escurel-review-preview
                      .view=${{sections:[{id:"draft-summary",title:"Technical summary",blocks:[{type:"facts",rows:[{label:"Target",value:h.target_page_id},{label:"Draft ID",value:h.draft_id},{label:"Author",value:b},{label:"Status",value:h.status},...h.base_sha256?[{label:"Base SHA",value:h.base_sha256.slice(0,16)}]:[],...f.boilerplateFields.length?[{label:"Metadata",value:f.boilerplateFields.map(_=>`${_.key}: ${_.toText??_.fromText??""}`).join(" \xB7 ")}]:[]]}]}],actions:[],forms:[]}}
                    ></escurel-review-preview>
                    <pre>${h.content}</pre>
                  </details>
                </div>
              `:this.errorMessage?c:o`<p class="muted loading-note">Loading draft…</p>`}
          </div>
        </main>
      `}let i=this.loadingPage||this.saving||this.deleting,s=this.saving?"Saving changes\u2026":this.deleting?"Deleting record\u2026":"Loading page\u2026",a=this.activePage?.page?.skill??e.pageId.split("/")[1]??"",d=this.skills.find(h=>h.id===a),l=this.rawMode?"Editing Markdown":`${d?.title??(a||"Record")} / ${Qe(e.pageId)}`,p=this.isPageDeletable(e);return o`
      <main class="pane-document">
        ${i?o`<div class="escurel-progress-bar" role="progressbar" aria-label=${s}></div>`:c}
        <div class="doc-toolbar">
          <span class="muted doc-path" title=${e.pageId}>${l}</span>
          <div class="toolbar-actions">
            ${this.activePage?o`<div class="doc-segmented" role="group" aria-label="View mode">
                  <button
                    type="button"
                    data-mode="read"
                    aria-pressed=${this.rawMode?"false":"true"}
                    @click=${()=>{this.rawMode=!1}}
                  >
                    Read
                  </button>
                  <button
                    type="button"
                    class="toggle-raw"
                    data-mode="edit"
                    aria-pressed=${this.rawMode?"true":"false"}
                    @click=${()=>{this.rawMode=!0}}
                  >
                    Edit
                  </button>
                </div>`:c}
            ${this.rawMode&&this.activePage?o`
                  <button
                    type="button"
                    class="primary save-raw"
                    data-action="save-raw"
                    ?disabled=${this.saving}
                    @click=${()=>void this.saveRaw()}
                  >
                    ${this.saving?o`<span class="escurel-spinner" aria-hidden="true"></span>Saving…`:"Save"}
                  </button>
                `:c}
            <details class="doc-overflow">
              <summary aria-label="More actions" title="More actions">⋯</summary>
              <div class="doc-overflow-menu" role="menu">
                <button
                  type="button"
                  role="menuitem"
                  data-action="copy-page-id"
                  @click=${()=>void this.copyPageId(e.pageId)}
                >
                  Copy page ID
                </button>
                ${p?o`<button
                      type="button"
                      role="menuitem"
                      class="danger"
                      data-action="delete-page"
                      ?disabled=${this.deleting}
                      @click=${()=>{this.closeOverflowMenus(),this.confirmDeletePageId=this.confirmDeletePageId===e.pageId?void 0:e.pageId}}
                    >
                      Delete…
                    </button>`:c}
              </div>
            </details>
            <button
              type="button"
              class="context-toggle"
              data-action="toggle-context"
              aria-expanded=${this.contextOpen?"true":"false"}
              aria-label="Toggle run and info rail"
              title="Toggle run & info rail"
              @click=${()=>this.toggleContextRail()}
            >
              ${ln()}
            </button>
          </div>
        </div>
        ${this.confirmDeletePageId===e.pageId?o`<div class="confirm-wrap">
              ${_e({message:`Delete "${this.resolvePageTitle(e.pageId,this.activePageModel?.title)}"?`,button:"Delete",detail:"Removes this record from Explore and search (archived in history)."},()=>void this.executeDeletePage(e.pageId,this.resolvePageTitle(e.pageId,this.activePageModel?.title),"page",this.activePage?.page?.skill),()=>{this.confirmDeletePageId=void 0},{busy:this.deleting,busyLabel:"Deleting\u2026"})}
            </div>`:c}
        ${t}
        ${this.renderPageDraftBanner(e.pageId)}
        ${this.rawMode?o`
              <div class="raw-wrap">
                <textarea
                  class="raw-editor"
                  aria-label="Raw Markdown editor"
                  .value=${this.rawContent}
                  @input=${h=>{this.rawContent=h.target.value}}
                ></textarea>
              </div>
            `:this.loadingPage&&!this.activePage?o`<p class="muted loading-note"><span class="escurel-spinner" aria-hidden="true"></span>Loading page…</p>`:this.errorMessage&&!this.activePageModel?c:o`
              <div class="doc-measure">
                <escurel-page-as-ui
                  .model=${this.activePageModel}
                  .hostCapabilities=${this.pageCapabilities}
                  .hideViewToggle=${!0}
                  .hasSideRail=${!0}
                  @escurel-message=${this.onPageMessage}
                ></escurel-page-as-ui>
                ${this.renderConnectionsSection()}
              </div>
            `}
      </main>
    `}inferEdgeSkill(e){if(e.skill&&e.skill.trim())return e.skill.trim();let t=e.page_id.replace(/\\/g,"/").split("/").filter(Boolean),i=t.indexOf("instances");return i>=0&&t[i+1]?t[i+1]:"other"}renderPageDraftBanner(e){let t=this.drafts.filter(a=>a.target_page_id===e);if(!t.length)return c;let i=t.length,s=t[0];return o`
      <div class="page-draft-banner" data-page-draft-banner role="status">
        <span>
          ${i} pending draft${i===1?"":"s"} for this page — Review in Inbox
        </span>
        <button
          type="button"
          data-action="open-inbox-draft"
          @click=${()=>this.dispatchEvent(new CustomEvent("escurel-open-inbox-draft",{detail:{draftId:s.draft_id},bubbles:!0,composed:!0}))}
        >
          Review in Inbox
        </button>
      </div>
    `}renderConnectionsSection(){let e=this.neighbours?.inbound??[],t=this.neighbours?.outbound??[],i=[...e,...t];if(!i.length)return c;let s=new Map;for(let d of i){let l=this.inferEdgeSkill(d),p=s.get(l);p?p.push(d):s.set(l,[d])}let a=[...s.entries()].sort((d,l)=>d[1].length!==l[1].length?l[1].length-d[1].length:d[0].localeCompare(l[0]));return o`
      <section class="connections-section" data-connections-section aria-label="Connections">
        <div class="section-heading">
          <span>Connections</span>
          <span class="count-badge">${i.length}</span>
        </div>
        <div class="connections-groups">
          ${a.map(([d,l])=>{let h=this.skills.find(u=>u.id===d)?.title??d;return o`
              <div class="connection-group" data-connection-skill=${d}>
                <div class="connection-group-head">
                  <span class="row-ellipsis">${h}</span>
                  <span class="count-badge">${l.length}</span>
                </div>
                ${l.map(u=>o`
                    <button
                      type="button"
                      class="connection-link"
                      data-connection-page=${u.page_id}
                      @click=${()=>void this.openEdge(u)}
                    >
                      <span class="row-ellipsis">${this.edgeTitle(u)}</span>
                      <span class="connection-dir">${u.direction==="inbound"?"\u2190":"\u2192"}</span>
                    </button>
                  `)}
              </div>
            `})}
        </div>
      </section>
    `}isPageDeletable(e){if(!this.canDeletePage||!this.transport?.deletePage)return!1;if(e.kind==="skill"){let t=this.skills.find(i=>i.id===e.skillId);return!!(t&&t.layer==="overlay"&&!Ie(t.id))}if(e.kind==="page"&&this.activePage){let t=this.activePage.page?.skill??"";if(Ie(t))return!1;let i=this.skills.find(d=>d.id===t);if(String(this.activePage.frontmatter?.layer??i?.layer??"overlay").startsWith("base@"))return!1;let a=i?.backend?.kind;return!(a==="sql_view"||a==="openapi"||a==="mcp")}return!1}async executeDeletePage(e,t,i,s){if(!(!this.transport?.deletePage||this.deleting)){this.deleting=!0,this.errorMessage="",this.statusMessage="";try{let a=await this.transport.deletePage(e);if(a?.ok===!1){let d=a.issues?.map(l=>l.message).filter(Boolean).join("; ")||`Could not delete ${t}.`;this.errorMessage=d,this.confirmDeletePageId=void 0;return}this.confirmDeletePageId=void 0,i==="page"&&s?this.openSkill(s):this.navigate({kind:"home"}),this.statusMessage=`Deleted: ${t}`,await this.bootstrap({preserveView:!0})}catch(a){this.errorMessage=Z(a),this.confirmDeletePageId=void 0}finally{this.deleting=!1}}}buildRailAbout(){let e=this.activeView,t=this.activePage;if(e.kind==="page"&&t?.page){let s=this.skills.find(p=>p.id===t.page?.skill)?.autonomy??"review",d=[{label:"Review",value:s==="auto"?"Auto-updated":s==="confirm"?"Confirm first":"Approval req."}];t.page.last_written_by&&d.push({label:"Updated",value:t.page.last_written_by});let l=[{label:"Skill",value:t.page.skill},{label:"Page ID",value:t.page.page_id}];return t.content_sha256&&l.push({label:"SHA-256",value:t.content_sha256.slice(0,16)}),{about:d,technical:l}}if(e.kind==="skill"){let s=this.skills.find(d=>d.id===e.skillId)?.autonomy??"review",a=s==="auto"?"Auto-updated":s==="confirm"?"Confirm first":"Approval req.";return{about:[{label:"Records",value:String((this.instancesBySkill[e.skillId]??[]).length)},{label:"Review",value:a}],technical:[{label:"Skill",value:e.skillId},{label:"Page ID",value:`markdown/skills/${e.skillId}.md`}]}}return e.kind==="draft"&&this.activeDraft?{about:[{label:"Target",value:W(this.activeDraft.target_page_id)},{label:"Status",value:this.activeDraft.status},{label:"Author",value:this.activeDraft.author==="anonymous"?"Local agent":this.activeDraft.author}],technical:[{label:"Draft ID",value:this.activeDraft.draft_id},{label:"Page ID",value:this.activeDraft.target_page_id}]}:{about:[{label:"Skills",value:String(this.userSkills.length)},...this.canListDrafts?[{label:"Pending drafts",value:String(this.drafts.length)}]:[]],technical:[]}}renderContextRail(){let e=this.activeView,t=this.neighbours?.inbound??[],i=this.neighbours?.outbound??[],s=[...t.map(u=>({direction:"inbound",title:this.edgeTitle(u),edge:u})),...i.map(u=>({direction:"outbound",title:this.edgeTitle(u),edge:u}))],{about:a,technical:d}=this.buildRailAbout(),l=e.kind==="page"?e.pageId:"",p=e.kind==="skill"?e.skillId:e.kind==="page"?this.activePage?.page?.skill??e.pageId.split("/")[1]??"":"",h=e.kind==="page"?this.activePageModel?.actions??[]:e.kind==="skill"?(this.skills.find(u=>u.id===e.skillId)?.actions??[]).filter(u=>u.kind==="event"&&u.event).map(u=>({skill:u.event,label:u.label})):[];return o`
      <aside class="pane-context" aria-label="Run and info rail">
        <escurel-run-rail
          .transport=${this.transport}
          .viewKind=${e.kind}
          .pageId=${l}
          .skillId=${p}
          .skills=${this.skills}
          .runtimes=${this.runtimes}
          .followUpActions=${h}
          .recentRuns=${this.recentRuns}
          .links=${s}
          .aboutRows=${a}
          .technicalRows=${d}
          .canShowRuns=${he(this.hostCapabilities,"show-runs")}
          .canOpenRun=${he(this.hostCapabilities,"open-run")}
          @escurel-rail-close=${()=>this.closeContextRail()}
          @escurel-rail-open-edge=${u=>void this.openEdge(u.detail.edge)}
          @escurel-rail-open-run=${u=>this.askHost("open-run",{runId:u.detail.runId})}
          @escurel-rail-show-runs=${u=>this.askHost("show-runs",{pageId:u.detail.pageId})}
          @escurel-rail-triggered=${u=>{this.statusMessage=`Queued run event ${u.detail.eventId}.`,l&&this.refreshRecentRunsForPage(l),this.dispatchEvent(new CustomEvent("escurel-run-triggered",{bubbles:!0,composed:!0,detail:{source:"explorer-rail",eventId:u.detail.eventId,runId:u.detail.runId}}))}}
        ></escurel-run-rail>
      </aside>
    `}render(){return o`
      <div
        class=${`shell${this.contextOpen?" context-open":""}`}
        @click=${this.onShellClick}
      >
        ${this.renderCatalogue()} ${this.renderDocument()} ${this.renderContextRail()}
      </div>
    `}};g([k({attribute:!1})],D.prototype,"hostCapabilities",2),g([k({type:Boolean})],D.prototype,"showDraftsInSidebar",2),g([k({attribute:!1})],D.prototype,"transport",2),g([k({type:String})],D.prototype,"initialPageId",2),g([k({type:String})],D.prototype,"initialSkillId",2),g([k({type:String})],D.prototype,"initialDraftId",2),g([m()],D.prototype,"skills",2),g([m()],D.prototype,"instancesBySkill",2),g([m()],D.prototype,"expandedSkills",2),g([m()],D.prototype,"loadedSkills",2),g([m()],D.prototype,"loadingSkills",2),g([m()],D.prototype,"drafts",2),g([m()],D.prototype,"canListDrafts",2),g([m()],D.prototype,"canDeletePage",2),g([m()],D.prototype,"confirmDeletePageId",2),g([m()],D.prototype,"deleting",2),g([m()],D.prototype,"searchQuery",2),g([m()],D.prototype,"searchHits",2),g([m()],D.prototype,"searching",2),g([m()],D.prototype,"activeView",2),g([m()],D.prototype,"activePage",2),g([m()],D.prototype,"activePageModel",2),g([m()],D.prototype,"activeDraft",2),g([m()],D.prototype,"activeDraftDiff",2),g([m()],D.prototype,"neighbours",2),g([m()],D.prototype,"recentRuns",2),g([m()],D.prototype,"contextOpen",2),g([m()],D.prototype,"isWideViewport",2),g([m()],D.prototype,"rawMode",2),g([m()],D.prototype,"rawContent",2),g([m()],D.prototype,"saving",2),g([m()],D.prototype,"loadingPage",2),g([m()],D.prototype,"statusMessage",2),g([m()],D.prototype,"errorMessage",2),g([m()],D.prototype,"loaded",2),g([m()],D.prototype,"runtimes",2),g([m()],D.prototype,"deciding",2),g([m()],D.prototype,"decidingAction",2),g([m()],D.prototype,"confirmDiscard",2),g([m()],D.prototype,"diffError",2),g([m()],D.prototype,"draftTab",2),g([m()],D.prototype,"failedSkills",2),g([m()],D.prototype,"draftsFailed",2);function cn(n){let r=/^---\r?\n([\s\S]*?)\r?\n---/.exec(n.content??"")?.[1];return(/^(?:title|name):[ \t]*(.+)$/m.exec(r??"")?.[1]??/^#[ \t]+(.+)$/m.exec(n.content??"")?.[1])?.trim().replace(/^(["'])(.*)\1$/,"$2")||W(n.target_page_id)}function _d(n){return{id:n||"page",description:"",required_frontmatter:[],optional_frontmatter:[],is_event_typed:!1,visibility:"public",owner_field:null,backend:{kind:"git"},capabilities:{writable:!0,granularity:"page",search:"hybrid",supports_crdt:!1},layer:"overlay",autonomy:"review"}}customElements.get("escurel-knowledge-explorer")||customElements.define("escurel-knowledge-explorer",D);function ds(n,r){let e=Array.from(n);if(e.length<=r)return n;if(r<=0)return"";if(r===1)return"\u2026";let t=r-1,i=Math.ceil(t/2),s=t-i;return`${e.slice(0,i).join("")}\u2026${s>0?e.slice(-s).join(""):""}`}function ls(n){let r=[],e=0;for(let t of n.matchAll(/\[\[([^[\]]+)\]\]/g)){t.index>e&&r.push({text:n.slice(e,t.index)});let[i="",s]=t[1].split("|"),a=i.split("::").pop().split(/[#@]/)[0];r.push({wikilink:t[0],label:s?.trim()||a.trim()||i}),e=t.index+t[0].length}return e<n.length&&r.push({text:n.slice(e)}),r}function He(n){switch(n){case"cancel":return{message:"Cancel this run?",detail:"Work already done is kept. The run stops and shows as cancelled.",button:"Cancel run"};case"pause":return{message:"Pause agents for the whole tenant?",detail:"New work waits until an admin resumes them. Runs in progress finish.",button:"Pause agents"};default:return}}var un=class extends P{static{this.properties={detail:{attribute:!1},nodeId:{type:String},confirming:{state:!0}}}static{this.styles=[B,Qt,ze,M`
      :host {
        display: block;
        padding: 12px 16px;
      }
      .kind {
        display: block;
        color: var(--escurel-muted);
        font-size: 0.85em;
        text-transform: uppercase;
        letter-spacing: 0.04em;
      }
      h2 {
        font-size: 1.2em;
        margin: 2px 0 8px;
      }
      .summary {
        margin: 0 0 12px;
        padding: 8px 10px;
        border-left: 3px solid var(--vscode-focusBorder);
        background: var(--vscode-editorWidget-background, transparent);
      }
      .summary.needs-you {
        border-left-color: var(--vscode-editorWarning-foreground);
      }
      .summary .needs {
        display: inline-block;
        margin-right: 8px;
        padding: 0 8px;
        border: 1px solid var(--vscode-editorWarning-foreground);
        border-radius: 9px;
        color: var(--vscode-editorWarning-foreground);
        font-size: 0.85em;
        font-weight: 600;
      }
      /* A wide, short panel: sections sit side by side instead of one long column. */
      .cols {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
        gap: 4px 28px;
        align-items: start;
      }
      .cols > section {
        margin-top: 8px;
      }
      .cols > .fields {
        display: grid;
        grid-template-rows: subgrid;
        grid-row: span 2;
      }
      .fields dl {
        grid-row: 2;
        align-self: start;
      }
      details.tech {
        margin-top: 14px;
        color: var(--escurel-muted);
      }
      details.tech summary {
        cursor: pointer;
      }
      details.tech summary:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }
      details.tech dl {
        margin-top: 8px;
      }
      .id {
        font-family: var(--vscode-editor-font-family, monospace);
      }
      button.copy {
        margin-left: 8px;
        padding: 0 6px;
        height: 20px;
        font: inherit;
        font-size: 0.85em;
        color: var(--vscode-button-secondaryForeground);
        background: var(--vscode-button-secondaryBackground);
        border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
        border-radius: 2px;
        cursor: pointer;
      }
      button.copy:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 1px;
      }
      h3 {
        font-size: 1em;
        margin: 0 0 8px;
      }
      section {
        margin-top: 16px;
      }
      .actions-wrapper {
        margin-bottom: 16px;
        display: flex;
        flex-direction: column;
        gap: 8px;
      }
      .links {
        display: flex;
        flex-wrap: wrap;
        gap: 4px 16px;
        margin: 6px 0 2px;
      }
      .link-button {
        appearance: none;
        background: none;
        border: 0;
        padding: 0;
        font: inherit;
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
        cursor: pointer;
      }
      .link-button:hover {
        color: var(--vscode-textLink-activeForeground);
      }
      .link-button:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }
      .actions {
        display: flex;
        flex-wrap: wrap;
        gap: 8px;
        align-items: center;
      }
      .control-button {
        appearance: none;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        height: 24px;
        padding: 0 10px;
        font-family: inherit;
        font-size: var(--escurel-font-size-ui, 12px);
        /* Secondary like run detail; only Approve plan is the primary action. */
        color: var(--vscode-button-secondaryForeground);
        background: var(--vscode-button-secondaryBackground);
        border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
        border-radius: 2px;
        cursor: pointer;
        user-select: none;
        box-sizing: border-box;
      }
      .control-button:hover:not([aria-disabled='true']) {
        background: var(
          --vscode-button-secondaryHoverBackground,
          var(--vscode-button-hoverBackground)
        );
      }
      .control-button.primary {
        color: var(--vscode-button-foreground);
        background: var(--vscode-button-background);
      }
      .control-button.primary:hover:not([aria-disabled='true']) {
        background: var(--vscode-button-hoverBackground);
      }
      .control-button:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 1px;
      }
      .control-button[aria-disabled='true'] {
        opacity: 0.5;
        cursor: not-allowed;
      }
      .control-hint {
        flex-basis: 100%;
        margin: 0;
        font-size: 0.9em;
        color: var(--escurel-muted);
      }
      dl {
        display: grid;
        grid-template-columns: minmax(70px, 140px) minmax(0, 1fr);
        align-items: baseline;
        gap: 6px 12px;
        margin: 0;
      }
      dt {
        color: var(--escurel-muted);
      }
      dd {
        margin: 0;
        overflow-wrap: anywhere;
      }
      button.wikilink {
        max-width: 100%;
        margin: 0 2px 2px 0;
        padding: 0 8px;
        border: 1px solid var(--escurel-border);
        border-radius: 9px;
        background: none;
        color: var(--vscode-textLink-foreground);
        font: inherit;
        text-align: left;
        overflow-wrap: break-word;
        cursor: pointer;
      }
      button.wikilink:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 1px;
      }
      /* In a narrow rail two columns leave a value a few letters per line: put it under its label. */
      @container (max-width: 340px) {
        .cols {
          grid-template-columns: minmax(0, 1fr);
        }
        dl {
          grid-template-columns: minmax(0, 1fr);
          gap: 0;
        }
        dd {
          margin-bottom: 8px;
        }
      }
      .tone-ok {
        color: var(--vscode-charts-green);
      }
      .tone-warn {
        color: var(--vscode-editorWarning-foreground);
      }
      .tone-error {
        color: var(--vscode-errorForeground);
      }
      .body {
        white-space: pre-wrap;
        overflow-wrap: anywhere;
      }
    `]}send(r){this.dispatchEvent(new CustomEvent("escurel-message",{detail:r,bubbles:!0,composed:!0}))}onStartSkill(r,e,t){this.send({type:"start-skill",skill:r,pageId:e,mode:t})}onSelectSkill(r,e,t){t==="skill"?this.send({type:"view-skill",skill:r}):this.send({type:"start-skill",skill:r,pageId:e,mode:t})}onRunControl(r){if(He(r)&&this.confirming!==r){this.confirming=r;return}this.confirming=void 0;let e=this.nodeId??this.detail?.actions?.runId;this.send({type:"run-control",action:r,runId:e})}renderSkillActions(r){return o`
      <div class="actions skills" role="group" aria-label="Skills">
        ${r.actions.map(e=>o`
            <escurel-split-button
              class="skill-button"
              noun="skill"
              .label=${e.label}
              title=${`Starts skill ${e.skill} with an agent on this page`}
              .header=${`skill ${e.skill}`}
              .items=${ss}
              @primary=${()=>this.onStartSkill(e.skill,r.pageId,"background")}
              @select=${t=>this.onSelectSkill(e.skill,r.pageId,t.detail)}
            ></escurel-split-button>
          `)}
      </div>
    `}renderControlActions(r){let e=r.find(t=>!t.enabled&&t.disabledReason)?.disabledReason;return o`
      <div class="actions controls" role="group" aria-label="Run controls">
        ${r.map(t=>o`
            <button
              class="control-button ${t.action==="approve"?"primary":""}"
              aria-disabled=${t.enabled?c:"true"}
              title=${t.disabledReason??t.hint??t.label}
              aria-describedby=${!t.enabled&&t.disabledReason?"control-hint":c}
              @click=${()=>t.enabled&&this.onRunControl(t.action)}
            >
              ${t.label}
            </button>
          `)}
        ${e?o`<p class="control-hint" id="control-hint">${e}</p>`:c}
        ${this.confirming&&He(this.confirming)?_e(He(this.confirming),()=>this.onRunControl(this.confirming),()=>this.confirming=void 0):c}
      </div>
    `}renderActions(r){if(!r)return c;let e=!!r.skills?.actions?.length,t=!!r.controls?.length;return!e&&!t?c:o`
      <div class="actions-wrapper">
        ${e?this.renderSkillActions(r.skills):c}
        ${t?this.renderControlActions(r.controls):c}
      </div>
    `}copy(r,e){navigator.clipboard?.writeText(e).catch(()=>{}),this.dispatchEvent(new CustomEvent("escurel-copied",{detail:r,bubbles:!0,composed:!0}))}renderValue(r){return r.tech&&r.v.length>24?o`<span class="id" title=${r.v}>${ds(r.v,24)}</span
      ><button
        type="button"
        class="copy"
        aria-label=${`Copy ${r.k}`}
        @click=${()=>this.copy(r.k,r.v)}
      >
        Copy
      </button>`:o`${ls(r.v).map(t=>"text"in t?t.text:o`<button
              type="button"
              class="wikilink"
              title=${t.wikilink}
              @click=${()=>this.send({type:"open-wikilink",wikilink:t.wikilink})}
            >
              ${t.label}
            </button>`)}`}renderRows(r){return o`<dl>
      ${r.map(e=>o`<dt>${e.k}</dt>
            <dd class=${e.tone?`tone-${e.tone}`:""}>${this.renderValue(e)}</dd>`)}
    </dl>`}render(){let r=this.detail;if(!r)return c;let e=r.rows.filter(s=>!s.tech&&s.v.trim()),t=r.rows.filter(s=>s.tech&&s.v.trim()),i=r.side.filter(s=>s.v.trim());return o`
      ${r.kindLabel?o`<span class="kind">${r.kindLabel}</span>`:c}
      <h2>${r.title}</h2>
      ${r.body?.trim()?o`<section>
              <h3>${r.bodyTitle}</h3>
              <div
                class="body"
                @escurel-wikilink=${s=>this.send({type:"open-wikilink",wikilink:s.detail})}
              >${G(r.body)}</div>
            </section>`:c}
      ${r.summary?.trim()?o`<p class="summary ${r.needsYou?"needs-you":""}">
              ${r.needsYou?o`<span class="needs">Needs you</span>`:c}${r.summary}
            </p>`:c}
      ${r.links?.length?o`<nav class="links" aria-label="Go to">
              ${r.links.map(s=>o`<button
                    class="link-button"
                    data-link=${s.id}
                    @click=${()=>this.send({type:"open-link",nodeId:this.nodeId??"",link:s.id})}
                  >
                    ${s.label}
                  </button>`)}
            </nav>`:c}
      ${this.renderActions(r.actions)}
      <div class="cols">
        ${e.length?o`<section class="fields">${this.renderRows(e)}</section>`:c}
        ${i.length?o`<section class="side fields">
                <h3>${r.sideTitle}</h3>
                ${this.renderRows(i)}
              </section>`:c}
        ${r.body?.trim()?o`<section>
                <h3>${r.bodyTitle}</h3>
                <div class="body">${r.body}</div>
              </section>`:c}
      </div>
      ${t.length?o`<details class="tech">
              <summary>Technical details</summary>
              ${this.renderRows(t)}
            </details>`:c}
    `}};customElements.get("escurel-thread-inspector")||customElements.define("escurel-thread-inspector",un);var pn=class extends P{constructor(){super(...arguments);this.onKeydown=e=>{e.key!=="Escape"||e.defaultPrevented||!this.shown||this.emit({type:"focus-canvas",rootEventId:this.shown.rootEventId})}}static{this.properties={shown:{attribute:!1},hostCapabilities:{attribute:!1}}}static{this.styles=[B,M`
      :host {
        display: block;
        height: 100%;
        overflow: auto;
        container-type: inline-size;
        box-sizing: border-box;
      }
      .empty {
        display: flex;
        align-items: center;
        gap: 14px;
        margin: 0;
        padding: 20px 16px;
        color: var(--escurel-muted);
      }
      .explain {
        display: block;
        margin: 6px 8px 4px auto;
        padding: 2px 6px;
        color: var(--vscode-textLink-foreground);
      }
      .empty svg {
        flex: none;
        width: 28px;
        height: 28px;
      }
      .empty p {
        margin: 0;
      }
      .empty .hint {
        font-size: 0.9em;
      }
    `]}connectedCallback(){super.connectedCallback(),this.addEventListener("keydown",this.onKeydown)}disconnectedCallback(){this.removeEventListener("keydown",this.onKeydown),super.disconnectedCallback()}emit(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}onInspectorMessage(e){e.stopPropagation();let t=this.shown,i=e.detail;t&&(i.type!=="start-skill"&&i.type!=="view-skill"&&i.type!=="run-control"&&i.type!=="open-link"&&i.type!=="open-wikilink"||this.emit({type:"details-action",rootEventId:t.rootEventId,message:i}))}render(){let e=this.shown,t=he(this.hostCapabilities,"explain-view")?o`<button
      class="explain"
      aria-label="Explain this view"
      title="Explain this view"
      @click=${()=>this.emit({type:"explain-view"})}
    >Explain this view</button>`:c;return e?o`${t}<escurel-thread-inspector
      .nodeId=${e.nodeId}
      .detail=${e.detail}
      @escurel-message=${this.onInspectorMessage}
    ></escurel-thread-inspector>`:o`${t}<div class="empty">
        <svg
          viewBox="0 0 16 16"
          fill="none"
          stroke="currentColor"
          stroke-width="1.2"
          aria-hidden="true"
        >
          <rect x="1.5" y="2.5" width="5" height="4" rx="0.8" />
          <rect x="9.5" y="9.5" width="5" height="4" rx="0.8" />
          <path d="M6.5 4.5h3v7h0" />
        </svg>
        <div>
          <p>Select a node in a thread to see its details.</p>
          <p class="hint">Click a card on the canvas, or press Enter on it.</p>
          <p class="hint how">
            How things connect: a signal starts a run (a skill at work); the run proposes changes;
            promoted changes become pages, which belong to a skill. Open any node's links to move
            between them.
          </p>
        </div>
      </div>`}};customElements.get("escurel-details")||customElements.define("escurel-details",pn);var Sd=4e3,gn=16e3,cs=24e3,Rd=/\x1B(?:[@-Z\\-_]|\[[0-?]*[ -/]*[@-~])/g,Td=new Set(["tool_call","tool_result","message","error","command","thinking","progress","system","result","stderr"]);function Ae(n){return n.replace(Rd,"")}function us(n){let r=atob(n),e=Uint8Array.from(r,t=>t.charCodeAt(0));return new TextDecoder("utf-8").decode(e)}function Id(n){if(typeof n!="string")return"message";let r=n.trim().toLowerCase();if(Td.has(r))return r;switch(r){case"assistant":case"text":case"stdout":return"message";case"tool_use":case"tool":return"tool_call";case"tool_output":return"tool_result";case"thought":case"reasoning":return"thinking";case"status":case"step":return"progress";case"info":case"warn":case"warning":case"init":return"system";case"final":case"outcome":return"result";default:return"message"}}function Dt(n){switch(n){case"tool_call":case"tool_result":case"command":return"tools";case"error":case"stderr":return"errors";default:return"output"}}function ps(n){return!Number.isFinite(n)||n<0?"0 B":n<1024?`${Math.round(n)} B`:n<1024*1024?`${(n/1024).toFixed(1).replace(/\.0$/,"")} KB`:`${(n/(1024*1024)).toFixed(1).replace(/\.0$/,"")} MB`}function hn(n){if(n===null)return"null";if(typeof n=="string"){let r=C(Ae(n),48);return JSON.stringify(r)}if(typeof n=="number"||typeof n=="boolean")return String(n);if(Array.isArray(n))return`[${n.length} item${n.length===1?"":"s"}]`;if(typeof n=="object"){let r=Object.keys(n);return r.length===0?"{}":`{${r.slice(0,2).map(t=>`${t}: ${Ed(n[t])}`).join(", ")}${r.length>2?", \u2026":""}}`}return String(n)}function Ed(n){return n===null?"null":typeof n=="string"?JSON.stringify(C(Ae(n),28)):typeof n=="number"||typeof n=="boolean"?String(n):Array.isArray(n)?`[${n.length}]`:"{\u2026}"}function hs(n){if(Array.isArray(n)){if(n.length===0)return"[]";let r=hn(n[0]);return n.length===1?`[${r}]`:`[${r}, \u2026 (${n.length} items)]`}if(n&&typeof n=="object"){let r=Object.entries(n);if(r.length===0)return"{}";let e=r.slice(0,4).map(([i,s])=>`${i}: ${hn(s)}`),t=r.length>4?`, +${r.length-4} more`:"";return C(`${e.join(", ")}${t}`,140)}return hn(n)}function fn(n){let r=n.trim();if(!r||r[0]!=="{"&&r[0]!=="[")return null;try{let e=JSON.parse(r);return e===null||typeof e!="object"?null:{compact:hs(e),pretty:JSON.stringify(e,null,2)}}catch{return null}}function Cd(n){for(let r of["input","args","arguments","output","payload","detail","data"])if(n[r]!==void 0&&n[r]!==null)return n[r]}function Ad(n){if(n!=null){if(typeof n=="string")return oe(Ae(n),cs).trim()||void 0;try{let r=JSON.stringify(n,null,2);return oe(Ae(r),cs)}catch{return}}}function Pd(n){for(let r of["summary","message","content","error","result"])if(typeof n[r]=="string"&&n[r]!=="")return n[r];return""}function Md(n){if(typeof n.text=="string"&&n.text.trim()!=="")return oe(Ae(n.text),gn).trim()||void 0}function Fd(n){if(typeof n.ts=="string"&&n.ts.trim()){let r=J(n.ts);return{...r?{ms:r.getTime()}:{},ts:C(n.ts,64)}}if(typeof n.timestamp=="string"&&n.timestamp.trim()){let r=J(n.timestamp);return{...r?{ms:r.getTime()}:{},ts:C(n.timestamp,64)}}if(typeof n.at_ms=="number"&&Number.isFinite(n.at_ms))return{ms:n.at_ms};if(typeof n.at=="string"&&n.at.trim()){let r=J(n.at);return{...r?{ms:r.getTime()}:{},ts:C(n.at,64)}}return{}}function gs(n){let r=n.split(/\r?\n/).filter(i=>i.trim().length>0),e=[];for(let[i,s]of r.entries()){if(e.length>=Sd)break;let a;try{let E=JSON.parse(s);E&&typeof E=="object"&&!Array.isArray(E)&&(a=E)}catch{}if(!a){e.push({i:0,kind:"message",attempt:1,summary:oe(Ae(s),gn).trim(),rawLine:s,line:i});continue}let d=Id(a.kind??a.type),l=typeof a.attempt=="number"&&Number.isFinite(a.attempt)&&a.attempt>=1?Math.floor(a.attempt):1,p=typeof a.name=="string"?a.name:typeof a.tool=="string"?a.tool:void 0,h=p?C(Ae(p),160):void 0,u=typeof a.args_digest=="string"?a.args_digest:typeof a.digest=="string"?a.digest:void 0,v=u?C(Ae(u),120):void 0,f=Cd(a),x=Ad(f),y=Md(a),w=Pd(a),b=w?oe(Ae(w),gn).trim():y??"";!b&&f!==void 0&&(b=hs(f));let{ms:_,ts:T}=Fd(a);e.push({i:0,kind:d,attempt:l,...h?{name:h}:{},...v?{digest:v}:{},summary:b,...y&&y!==b?{text:y}:{},...x?{detail:x}:{},...T?{ts:T}:{},rawLine:s,..._!==void 0?{at:_}:{},line:i})}let t=e.reduce((i,s)=>s.at===void 0?i:i===void 0?s.at:Math.min(i,s.at),void 0);return e.map(({at:i,line:s,...a},d)=>({...a,i:d,...i!==void 0&&t!==void 0?{offsetMs:Math.max(0,i-t)}:{}}))}var xs=[{kind:"tool_call",glyph:"\u2192",word:"Tool call",plural:"Tool calls"},{kind:"tool_result",glyph:"\u2190",word:"Result",plural:"Results"},{kind:"message",glyph:"\xB6",word:"Message",plural:"Messages"},{kind:"thinking",glyph:"\u25E6",word:"Thinking",plural:"Thinking"},{kind:"progress",glyph:"\xB7",word:"Progress",plural:"Progress"},{kind:"system",glyph:"i",word:"System",plural:"System"},{kind:"result",glyph:"\u2713",word:"Result",plural:"Final results"},{kind:"error",glyph:"!",word:"Error",plural:"Errors"},{kind:"stderr",glyph:"!",word:"Stderr",plural:"Stderr"},{kind:"command",glyph:"$",word:"Command",plural:"Commands"}],Dd=new Map(xs.map(n=>[n.kind,n])),Ld={kind:"message",glyph:"\xB6",word:"Message",plural:"Messages"},Bd=/(?:^|\n)(?:#{1,6} |[-*+] |\d+[.)] |> |```|---)|\*\*|`|\[[^\]]+\]\([^)]+\)|\[\[[^\]]+\]\]|\n\n/;function ys(n){return Dd.get(n)??Ld}function Lt(n){if(n.kind==="message"){let r=n.name?.trim().toLowerCase();if(r==="thinking"||r==="result"||r==="progress")return r}return n.kind==="error"&&n.name?.trim().toLowerCase()==="stderr"?"stderr":n.kind}function mn(n){return n.kind==="error"||n.kind==="stderr"}function zd(n){return n.kind==="tool_call"||n.kind==="tool_result"||n.kind==="command"}function Sr(n){switch(Lt(n)){case"thinking":return{glyph:"\u25E6",word:"Thinking"};case"progress":return{glyph:"\xB7",word:"Progress"};case"result":return{glyph:"\u2713",word:"Final result"};case"stderr":return{glyph:"!",word:"Stderr"};default:{let e=ys(n.kind);return{glyph:e.glyph,word:e.word}}}}function fs(n,r=120){let e=n.replace(/\r\n?/g,`
`).split(`
`).find(t=>t.trim().length>0)?.trim()??"";return e.length<=r?e:`${e.slice(0,r-1)}\u2026`}function ms(n,r){let e=/^(mcp__[^_]+__)(.+)$/.exec(n);return e?o`<span class="name" title=${r}
      ><span class="name-ns">${e[1]}</span>${e[2]}</span
    >`:o`<span class="name" title=${r}>${n}</span>`}function vs(n){return n?Bd.test(n)?o`<div class="summary md">${G(n)}</div>`:o`<div class="summary plain-text">${n}</div>`:o``}function bs(n){return n.raw!==void 0?n.raw:n.records.map(r=>{if(r.rawLine)return r.rawLine;let e={...r.ts?{ts:r.ts}:{},attempt:r.attempt,kind:r.kind,...r.name?{name:r.name}:{},...r.digest?{args_digest:r.digest}:{},summary:r.summary,...r.text?{text:r.text}:{}};return JSON.stringify(e)}).join(`
`)}function Od(n){return n.map(r=>{let e=r.offsetMs!==void 0?`+${at(r.offsetMs,{tenths:!0})} `:"",t=Sr(r).word,i=r.name&&!["thinking","result","progress","stderr"].includes(r.name)?` ${r.name}`:"",s=r.detail??r.text??r.summary;return`[attempt ${r.attempt}] ${e}${t}${i}: ${s}`.trim()}).join(`
`)}var fe=class extends P{constructor(){super(...arguments);this.runId="";this.showLocalLogAction=!1;this.category="all";this.hiddenKinds=new Set;this.searchQuery="";this.viewMode="pretty";this.copied=!1}static{this.styles=[B,ie,M`
      :host {
        display: block;
      }

      .toolbar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        padding: 8px 10px;
        margin: 0 0 8px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-sideBar-background, var(--vscode-editorWidget-background, #f8fafc));
      }

      .segmented {
        display: inline-flex;
        border: 1px solid var(--escurel-border);
        border-radius: 6px;
        overflow: hidden;
        background: var(--vscode-editor-background, #ffffff);
      }

      .segmented button {
        font: inherit;
        font-size: 0.88em;
        border: 0;
        border-radius: 0;
        padding: 4px 9px;
        background: transparent;
        color: var(--escurel-muted);
        cursor: pointer;
        display: inline-flex;
        align-items: center;
        gap: 4px;
        white-space: nowrap;
      }

      .segmented button + button {
        border-left: 1px solid var(--escurel-border);
      }

      .segmented button:hover {
        background: var(--vscode-list-hoverBackground, rgba(15, 23, 42, 0.04));
        color: var(--vscode-foreground);
      }

      .segmented button[aria-pressed='true'] {
        background: var(--vscode-list-inactiveSelectionBackground, rgba(11, 79, 74, 0.09));
        color: var(--vscode-foreground);
        font-weight: 600;
      }

      .pill-count {
        font-size: 0.85em;
        color: var(--escurel-muted);
        font-variant-numeric: tabular-nums;
      }

      .tx-search {
        flex: 1 1 160px;
        min-width: 120px;
        max-width: 280px;
        font: inherit;
        font-size: 0.9em;
        padding: 4px 8px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, var(--vscode-editor-background, #ffffff));
        color: var(--vscode-input-foreground, var(--vscode-foreground));
      }

      .tx-search:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: -1px;
      }

      .toolbar-right {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        margin-left: auto;
      }

      .tx-btn {
        font: inherit;
        font-size: 0.88em;
        color: var(--vscode-button-secondaryForeground, var(--vscode-foreground));
        background: var(--vscode-button-secondaryBackground, var(--vscode-editor-background));
        border: 1px solid var(--vscode-button-border, var(--escurel-border));
        border-radius: 6px;
        padding: 4px 10px;
        cursor: pointer;
        white-space: nowrap;
      }

      .tx-btn:hover:not([aria-disabled='true']) {
        background: var(--vscode-button-secondaryHoverBackground, var(--vscode-list-hoverBackground));
      }

      button:focus-visible,
      summary:focus-visible,
      .records:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }

      button[aria-disabled='true'] {
        opacity: 0.55;
        cursor: not-allowed;
      }

      .subtoolbar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        margin: 0 0 10px;
        font-size: 0.85em;
      }

      .kinds {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
      }

      .kind-filter {
        font: inherit;
        color: var(--vscode-foreground);
        background: transparent;
        border: 1px solid var(--escurel-border);
        border-radius: 999px;
        padding: 1px 8px;
        cursor: pointer;
      }

      .kind-filter:hover {
        background: var(--vscode-list-hoverBackground, rgba(15, 23, 42, 0.04));
      }

      .kind-filter[aria-pressed='false'] {
        background: transparent;
        color: var(--escurel-muted);
        text-decoration: line-through;
        opacity: 0.72;
      }

      .stepper {
        display: flex;
        align-items: center;
        gap: 6px;
        margin-left: auto;
      }

      .stepper button {
        font: inherit;
        color: var(--vscode-button-secondaryForeground, var(--vscode-foreground));
        background: var(--vscode-button-secondaryBackground, transparent);
        border: 1px solid var(--vscode-button-border, var(--escurel-border));
        border-radius: 6px;
        padding: 2px 8px;
        cursor: pointer;
      }

      .step-status,
      .match-count {
        color: var(--escurel-muted);
        font-variant-numeric: tabular-nums;
      }

      .records {
        list-style: none;
        margin: 0;
        padding: 0;
        display: flex;
        flex-direction: column;
        gap: 6px;
      }

      .attempt-divider {
        display: flex;
        align-items: center;
        gap: 10px;
        margin: 8px 0 2px;
        color: var(--escurel-muted);
        font-size: 0.8em;
        font-weight: 600;
        text-transform: uppercase;
        letter-spacing: 0.04em;
      }

      .attempt-divider:first-child {
        margin-top: 0;
      }

      .attempt-divider::after {
        content: '';
        flex: 1;
        height: 1px;
        background: var(--escurel-border);
      }

      .record {
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        padding: 8px 12px;
        background: var(--vscode-editor-background, #ffffff);
      }

      .record[aria-current='step'] {
        background: var(--vscode-list-inactiveSelectionBackground);
        outline: 1px solid var(--vscode-focusBorder);
      }

      .record[data-role='thinking'],
      .record[data-role='progress'],
      .record[data-role='system'] {
        background: var(--vscode-sideBar-background, rgba(15, 23, 42, 0.02));
      }

      .record[data-role='result'] {
        border-left: 3px solid color-mix(in srgb, var(--escurel-run, #047857) 58%, transparent);
      }

      .record.error {
        border-color: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 30%, var(--escurel-border));
        border-left: 3px solid color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 68%, transparent);
        background: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 4%, var(--vscode-editor-background, #ffffff));
      }

      .record-head {
        display: flex;
        flex-wrap: wrap;
        align-items: baseline;
        gap: 6px 10px;
        margin-bottom: 4px;
      }

      .kind {
        font-weight: 600;
        font-size: 0.88em;
        white-space: nowrap;
        color: var(--vscode-foreground);
      }

      .record[data-role='thinking'] .kind,
      .record[data-role='progress'] .kind,
      .record[data-role='system'] .kind {
        color: var(--escurel-muted);
      }

      .record.error .kind {
        color: var(--vscode-errorForeground);
      }

      .glyph {
        display: inline-block;
        width: 1.1em;
        margin-right: 3px;
        text-align: center;
        opacity: 0.8;
      }

      .name {
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
        font-size: 0.9em;
        font-weight: 600;
        padding: 1px 6px;
        border-radius: 5px;
        background: var(--vscode-textCodeBlock-background, rgba(15, 23, 42, 0.05));
        overflow-wrap: anywhere;
      }

      .name-ns {
        font-weight: 400;
        color: var(--escurel-muted);
      }

      .record-meta-right {
        margin-left: auto;
        display: inline-flex;
        align-items: baseline;
        gap: 8px;
        white-space: nowrap;
        color: var(--escurel-muted);
        font-size: 0.84em;
        font-variant-numeric: tabular-nums;
      }

      .offset,
      .when {
        color: var(--escurel-muted);
        font-variant-numeric: tabular-nums;
      }

      .summary {
        line-height: 1.55;
        overflow-wrap: anywhere;
      }

      .summary.plain-text {
        white-space: pre-wrap;
      }

      .record.error .summary {
        color: var(--vscode-foreground);
      }

      .tool-disclosure,
      .thinking-disclosure {
        margin: 0;
      }

      .tool-disclosure > summary,
      .thinking-disclosure > summary {
        list-style: none;
        display: flex;
        flex-wrap: wrap;
        align-items: baseline;
        gap: 6px 8px;
        cursor: pointer;
        user-select: none;
      }

      .tool-disclosure > summary::-webkit-details-marker,
      .thinking-disclosure > summary::-webkit-details-marker {
        display: none;
      }

      .chevron {
        display: inline-block;
        font-size: 0.78em;
        color: var(--escurel-muted);
        transition: transform 0.14s ease;
      }

      details[open] > summary .chevron {
        transform: rotate(90deg);
      }

      .tool-preview {
        flex: 1 1 180px;
        min-width: 0;
        color: var(--escurel-muted);
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
        font-size: 0.88em;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }

      .tool-body,
      .thinking-body {
        margin-top: 8px;
        padding-top: 8px;
        border-top: 1px solid var(--escurel-border);
      }

      .tx-json,
      .tx-body-text,
      .tx-raw {
        margin: 0;
        padding: 10px 12px;
        border-radius: 6px;
        background: var(--vscode-textCodeBlock-background, rgba(15, 23, 42, 0.04));
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
        font-size: 0.88em;
        line-height: 1.48;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        overflow: auto;
        max-height: 24em;
      }

      .tx-raw {
        border: 1px solid var(--escurel-border);
        max-height: 44em;
      }

      .tx-digest {
        margin-top: 6px;
        font-size: 0.8em;
        color: var(--escurel-muted);
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
      }

      .note {
        color: var(--escurel-muted);
      }

      .empty-card {
        padding: 20px 16px;
        border: 1px dashed var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-sideBar-background, transparent);
        display: flex;
        flex-direction: column;
        align-items: flex-start;
        gap: 10px;
      }

      .transcript-empty {
        margin: 0;
        color: var(--escurel-muted);
      }

      .transcript-empty.failed {
        color: var(--vscode-errorForeground);
      }

      .empty-actions {
        display: flex;
        flex-wrap: wrap;
        gap: 8px;
      }
    `]}disconnectedCallback(){clearTimeout(this.copyTimer),super.disconnectedCallback()}willUpdate(e){e.has("state")&&this.state?.status!=="ready"&&(this.cursor=void 0)}matchesSearch(e,t){return t?[e.name,e.summary,e.text,e.detail,e.kind,e.ts,e.digest].filter(Boolean).join(`
`).toLowerCase().includes(t):!0}shown(e){let t=this.searchQuery.trim().toLowerCase();return e.filter(i=>this.category!=="all"&&Dt(i.kind)!==this.category||this.hiddenKinds.has(i.kind)?!1:this.matchesSearch(i,t))}selectCategory(e){this.category=e,e==="all"&&(this.hiddenKinds=new Set),this.cursor=void 0}toggleKind(e){let t=new Set(this.hiddenKinds);t.has(e)?t.delete(e):t.add(e),this.hiddenKinds=t,this.cursor=void 0}step(e,t){t!==0&&(this.cursor=Math.min(Math.max(0,e),t-1))}async begin(e){this.step(0,e),await this.updateComplete,this.renderRoot.querySelector(".step-next")?.focus()}onKey(e,t){if(this.cursor===void 0)return;let s={ArrowRight:this.cursor+1,ArrowDown:this.cursor+1,ArrowLeft:this.cursor-1,ArrowUp:this.cursor-1,Home:0,End:t-1}[e.key];s!==void 0&&(e.preventDefault(),this.step(s,t))}emitRetry(){this.dispatchEvent(new CustomEvent("escurel-transcript-retry",{detail:{runId:this.runId},bubbles:!0,composed:!0}))}emitOpenRunnerLog(){this.dispatchEvent(new CustomEvent("escurel-open-runner-log",{detail:{runId:this.runId},bubbles:!0,composed:!0,cancelable:!0}))}async copyLog(e,t){let i=this.viewMode==="raw"?bs(e):Od(t);try{await navigator.clipboard?.writeText(i)}catch{}this.copied=!0,clearTimeout(this.copyTimer),this.copyTimer=setTimeout(()=>{this.copied=!1},1500)}renderEmptyState(e,t){return o`<div class="empty-card">
      <p class="transcript-empty ${t?"failed":""}" role=${t?"alert":"status"}>
        ${e}
      </p>
      <div class="empty-actions">
        <button type="button" class="tx-btn tx-retry" @click=${()=>this.emitRetry()}>
          Retry
        </button>
        ${this.showLocalLogAction?o`<button
              type="button"
              class="tx-btn tx-open-runner-log"
              @click=${()=>this.emitOpenRunnerLog()}
            >
              Open local runner.log
            </button>`:c}
      </div>
    </div>`}renderToolRecord(e,t,i){let s=Sr(e),a=e.detail??e.text??e.summary,d=fn(a)??fn(e.summary),l=d?d.compact:fs(e.summary||a),p=d?d.pretty:a,h=e.offsetMs!==void 0?`+${at(e.offsetMs,{tenths:!0})}`:"";return o`<li
      class="record ${mn(e)?"error":""}"
      data-kind=${e.kind}
      data-role=${Lt(e)}
      aria-current=${i?"step":c}
    >
      <details class="tool-disclosure">
        <summary>
          <span class="chevron" aria-hidden="true">▸</span>
          <span class="kind"
            ><span class="glyph" aria-hidden="true">${s.glyph}</span>${s.word}</span
          >
          ${e.name?ms(e.name,e.digest??e.name):c}
          ${l?o`<span class="tool-preview">${l}</span>`:c}
          <span class="record-meta-right">
            ${t?o`<span class="when">attempt ${e.attempt}</span>`:c}
            ${h?o`<span class="offset" title=${e.ts??""}>${h}</span>`:c}
          </span>
        </summary>
        <div class="tool-body">
          ${p?o`<pre class=${d?"tx-json":"tx-body-text"}>${p}</pre>`:e.digest?o`<p class="note">
                  Arguments are digested for security; inspect the corresponding gateway call in
                  Detail for redacted summaries.
                </p>`:o`<p class="note">No payload recorded for this call.</p>`}
          ${e.digest?o`<div class="tx-digest">Args digest: ${e.digest}</div>`:c}
        </div>
      </details>
    </li>`}renderThinkingRecord(e,t,i){let s=Sr(e),a=e.text??e.summary,d=fs(e.summary||a,110),l=a.length<=160&&!a.includes(`
`),p=e.offsetMs!==void 0?`+${at(e.offsetMs,{tenths:!0})}`:"";return o`<li
      class="record"
      data-kind=${e.kind}
      data-role=${Lt(e)}
      aria-current=${i?"step":c}
    >
      <details class="thinking-disclosure" ?open=${l}>
        <summary>
          <span class="chevron" aria-hidden="true">▸</span>
          <span class="kind"
            ><span class="glyph" aria-hidden="true">${s.glyph}</span>${s.word}</span
          >
          ${!l&&d?o`<span class="tool-preview">${d}</span>`:c}
          <span class="record-meta-right">
            ${t?o`<span class="when">attempt ${e.attempt}</span>`:c}
            ${p?o`<span class="offset" title=${e.ts??""}>${p}</span>`:c}
          </span>
        </summary>
        <div class="thinking-body">${vs(a)}</div>
      </details>
    </li>`}renderStandardRecord(e,t,i){let s=Sr(e),a=Lt(e),d=e.text??e.summary,l=e.name&&["thinking","result","progress","stderr"].includes(e.name.trim().toLowerCase()),p=e.offsetMs!==void 0?`+${at(e.offsetMs,{tenths:!0})}`:"";return o`<li
      class="record ${mn(e)?"error":""}"
      data-kind=${e.kind}
      data-role=${a}
      aria-current=${i?"step":c}
    >
      <div class="record-head">
        <span class="kind"
          ><span class="glyph" aria-hidden="true">${s.glyph}</span>${s.word}</span
        >
        ${e.name&&!l?ms(e.name,e.digest??e.name):c}
        <span class="record-meta-right">
          ${t?o`<span class="when">attempt ${e.attempt}</span>`:c}
          ${p?o`<span class="offset" title=${e.ts??""}>${p}</span>`:c}
        </span>
      </div>
      ${mn(e)?o`<div class="summary plain-text">${d}</div>`:vs(d)}
    </li>`}render(){let e=this.state;if(!e||e.status==="loading")return o`<p class="note" role="status">Loading the transcript…</p>`;if(e.status!=="ready")return this.renderEmptyState(e.message,e.status==="error");if(e.records.length===0)return this.renderEmptyState("The transcript is empty.",!1);let t=this.shown(e.records),i=this.viewMode==="pretty"&&this.cursor!==void 0,s=i?t.slice(0,this.cursor+1):t,a=i?t[this.cursor]:void 0,d=new Set(e.records.map(u=>u.attempt)).size,l={all:e.records.length,output:e.records.filter(u=>Dt(u.kind)==="output").length,tools:e.records.filter(u=>Dt(u.kind)==="tools").length,errors:e.records.filter(u=>Dt(u.kind)==="errors").length},p=this.viewMode==="raw"?bs(e):"",h;return o`
      <div class="toolbar">
        <div class="segmented" role="group" aria-label="Filter transcript">
          ${[["all","All",l.all],["output","Output",l.output],["tools","Tools",l.tools],["errors","Errors",l.errors]].map(([u,v,f])=>o`<button
              type="button"
              data-filter=${u}
              aria-pressed=${this.category===u?"true":"false"}
              @click=${()=>this.selectCategory(u)}
            >
              ${v}<span class="pill-count">${f}</span>
            </button>`)}
        </div>
        <input
          type="search"
          class="tx-search"
          aria-label="Search transcript"
          placeholder="Search log…"
          .value=${this.searchQuery}
          @input=${u=>{this.searchQuery=u.target.value,this.cursor=void 0}}
        />
        <div class="toolbar-right">
          ${this.searchQuery.trim()?o`<span class="match-count">${t.length} of ${e.records.length}</span>`:c}
          <div class="segmented" role="group" aria-label="Transcript format">
            <button
              type="button"
              data-view="pretty"
              aria-pressed=${this.viewMode==="pretty"?"true":"false"}
              @click=${()=>{this.viewMode="pretty"}}
            >
              Pretty
            </button>
            <button
              type="button"
              data-view="raw"
              aria-pressed=${this.viewMode==="raw"?"true":"false"}
              @click=${()=>{this.viewMode="raw",this.cursor=void 0}}
            >
              Raw
            </button>
          </div>
          <button
            type="button"
            class="tx-btn tx-copy"
            @click=${()=>void this.copyLog(e,s)}
          >
            ${this.copied?"Copied":"Copy"}
          </button>
        </div>
      </div>

      ${this.viewMode==="raw"?o`<pre class="tx-raw" aria-label="Raw JSONL transcript">${p}</pre>`:o`
            <div class="subtoolbar">
              <div class="kinds" role="group" aria-label="Show kinds">
                ${xs.map(({kind:u,plural:v})=>{let f=e.records.filter(x=>x.kind===u).length;return f?o`<button
                        type="button"
                        class="kind-filter"
                        aria-pressed=${this.hiddenKinds.has(u)?"false":"true"}
                        @click=${()=>this.toggleKind(u)}
                      >
                        ${v} (${f})
                      </button>`:c})}
              </div>
              <div class="stepper" role="group" aria-label="Replay">
                ${i?o`
                      <button
                        type="button"
                        aria-disabled=${this.cursor===0?"true":c}
                        @click=${()=>this.step(this.cursor-1,t.length)}
                      >
                        Previous
                      </button>
                      <button
                        type="button"
                        class="step-next"
                        aria-disabled=${this.cursor===t.length-1?"true":c}
                        @click=${()=>this.step(this.cursor+1,t.length)}
                      >
                        Next
                      </button>
                      <button type="button" @click=${()=>this.cursor=void 0}>
                        Show all
                      </button>
                      <span class="step-status" role="status" aria-live="polite"
                        >Step ${this.cursor+1} of ${t.length}:
                        ${ys(a.kind).word}</span
                      >
                    `:o`<button
                      type="button"
                      aria-disabled=${t.length===0?"true":c}
                      @click=${()=>void this.begin(t.length)}
                    >
                      Step through
                    </button>`}
              </div>
            </div>
            ${t.length===0?o`<p class="transcript-empty">
                  ${this.searchQuery.trim()?`No records matching "${this.searchQuery.trim()}".`:"No records match the active filter."}
                </p>`:o`<ol
                  class="records"
                  aria-label="Transcript"
                  tabindex=${i?"0":c}
                  @keydown=${u=>this.onKey(u,t.length)}
                >
                  ${s.map(u=>{let v=d>1&&u.attempt!==h;h=u.attempt;let f=d>1||u.attempt>1,x=!!(a&&a.i===u.i),y=zd(u)?this.renderToolRecord(u,f,x):Lt(u)==="thinking"?this.renderThinkingRecord(u,f,x):this.renderStandardRecord(u,f,x);return v?o`<li class="attempt-divider" role="presentation">
                            <span>Attempt ${u.attempt}</span>
                          </li>
                          ${y}`:y})}
                </ol>`}
          `}
    `}};g([k({attribute:!1})],fe.prototype,"state",2),g([k({type:String})],fe.prototype,"runId",2),g([k({type:Boolean})],fe.prototype,"showLocalLogAction",2),g([m()],fe.prototype,"category",2),g([m()],fe.prototype,"hiddenKinds",2),g([m()],fe.prototype,"searchQuery",2),g([m()],fe.prototype,"viewMode",2),g([m()],fe.prototype,"copied",2),g([m()],fe.prototype,"cursor",2);customElements.get("escurel-run-transcript")||customElements.define("escurel-run-transcript",fe);function ks(n){if(n<1024)return`${n} B`;let r=e=>String(Math.round(e*10)/10);return n<1024*1024?`${r(n/1024)} KB`:`${r(n/(1024*1024))} MB`}function ws(n){if(n<1)return"< 1 ms";if(n<1e3)return`${Math.round(n)} ms`;let r=n/1e3;if(r<60)return`${Math.round(r*10)/10} s`;let e=Math.round(r);return`${Math.floor(e/60)} min ${e%60} s`}var Nd={list_inbox:"Read the inbox",list_events:"Read events",list_instances:"Looked up records",list_skills:"Read the skills",query_instance:"Queried records",expand:"Opened a page",read_page:"Read a page",search:"Searched",resolve:"Followed a link",neighbours:"Looked at related pages",create_draft:"Proposed a change",update_page:"Changed a page",capture_event:"Filed an event",assign_event:"Handed an event on",apply_op:"Edited a page",close_session:"Saved its edits",report_progress:"Reported progress"};function Hd(n){let r=Nd[n];if(r)return r;let e=n.replace(/[_-]+/g," ").trim();return e?e.charAt(0).toUpperCase()+e.slice(1):"Tool call"}var qd="The gateway records the size and timing of each call, not its arguments or its result.",Vd="Open a step to see what it asked and what came back. Both are shortened, and credentials are removed.";function Ss(n){return n.some(r=>r.argsSummary||r.resultSummary)?Vd:qd}function Bt(n){if(!n)return"";try{return JSON.stringify(JSON.parse(n),null,2)}catch{return n}}function $s(n){if(n<=0)return"0";if(n<1e3)return`${Math.round(n)} ms`;if(n<6e4)return`${Math.round(n/100)/10} s`;let r=Math.round(n/1e3),e=Math.floor(r/60),t=r%60;return t===0?`${e} min`:`${e} min ${t} s`}var Wd=1e4,jd=1,Ud=90,_s=[1,2,5,10,20,50,100,200,500,1e3,2e3,5e3,1e4,15e3,3e4,6e4,12e4,3e5,6e5,18e5,36e5],Gd=1e4,Kd=5;function vn(n){let r=n.map(e=>J(e.at)?.getTime());if(!(n.length===0||r.some(e=>e===void 0)))return r}function bn(n){return n.length>1&&n.every(r=>r===n[0])}function Rs(n,r,e){let t=Math.min(...n),i=J(e)?.getTime();if(i===void 0||i>=t)return t;let s=Math.max(...r.map((d,l)=>n[l]+d.durationMs));return t-i>Math.max(Gd,(s-t)*Kd)?t:i}function Ts(n,r){let e=vn(n);if(!e||bn(e))return;let t=Rs(e,n,r),i=Math.max(...n.map((s,a)=>e[a]+s.durationMs));return{zero:t,totalMs:Math.max(i-t,1)}}function Is(n){let r=vn(n);return r&&bn(r)?`All ${n.length} steps ran within the same second.`:void 0}function Es(n,r){let e=Ts(n,r);if(!e)return;let t=_s.find(s=>e.totalMs/s<=5)??_s.at(-1),i=[];for(let s=0;s<=e.totalMs;s+=t){let a=s/e.totalMs*100;a<=Ud&&i.push({percent:a,label:$s(s)})}return{totalMs:e.totalMs,ticks:i,endLabel:$s(e.totalMs)}}function Cs(n,r){let e=vn(n),t=J(r)?.getTime(),i=t!==void 0&&e&&!bn(e)?Rs(e,n,r):t,s=n.reduce((l,p)=>Math.max(l,p.durationMs),0),a=Ts(n,r),d=l=>a&&a.totalMs<Wd&&l>=1&&l%1e3!==0?`${Math.round(l)} ms`:ws(l);return n.map((l,p)=>{let h=J(l.at)?.getTime(),u=l.status==="error"||l.status==="rejected",v=s>0?Math.round(l.durationMs/s*100):0,f=0,x=v;return a&&h!==void 0&&(x=Math.min(100,Math.max(l.durationMs/a.totalMs*100,jd)),f=Math.min((h-a.zero)/a.totalMs*100,100-x)),{seq:l.seq,ordinal:p+1,tool:l.tool,label:Hd(l.tool),outcome:l.status==="error"?"failed":l.status,failed:u,detail:l.errorCode??"",offset:i!==void 0&&h!==void 0?`+${d(Math.max(0,h-i))}`.replace("+< 1 ms","+0 ms"):"",duration:ws(l.durationMs),barPercent:v,leftPercent:f,widthPercent:x,sizes:`sent ${ks(l.bytes.request)} \xB7 received ${ks(l.bytes.response)}`,args:Bt(l.argsSummary),result:Bt(l.resultSummary)}})}var As={ATTRIBUTE:1,CHILD:2,PROPERTY:3,BOOLEAN_ATTRIBUTE:4,EVENT:5,ELEMENT:6},Ps=n=>(...r)=>({_$litDirective$:n,values:r}),Rr=class{constructor(r){}get _$AU(){return this._$AM._$AU}_$AT(r,e,t){this._$Ct=r,this._$AM=e,this._$Ci=t}_$AS(r,e){return this.update(r,e)}update(r,e){return this.render(...e)}};var xn=class extends Rr{constructor(e){super(e);this.prev=new Map;if(e.type!==As.ELEMENT)throw new Error("cspStyle() can only be used in element position (<div ${cspStyle(...)}>).")}render(e){return we}update(e,[t]){let s=e.element.style,a=new Map;for(let[d,l]of Object.entries(t))l==null||l===""||a.set(d,String(l));for(let d of this.prev.keys())a.has(d)||s.removeProperty(d);for(let[d,l]of a)this.prev.get(d)!==l&&s.setProperty(d,l);return this.prev=a,we}},me=Ps(xn);var Qd=n=>n.slice(-6);function Tr(n){let r=n.targetPageId?W(n.targetPageId):"";return{title:n.skill&&r?`${n.skill} on ${r}`:n.skill||`Run ${Qd(n.runId)}`,id:n.runId}}var Yd=new Set(["processed","failed","dead_letter","cancelled"]);function Ms(n,r){return n==="in_progress"&&Yd.has(r)?"unfinished":n}var Ir=n=>Math.round(n).toLocaleString("en-US");function Fs(n){let r=(e,t)=>`${e.toFixed(1).replace(/\.0$/,"")}${t}`;return n<1e3?String(Math.round(n)):n<1e6?r(n/1e3,"k"):r(n/1e6,"M")}function Jd(n){return n===0?"$0":n>=1?`$${n.toFixed(2)}`:`$${Number(n.toPrecision(2))}`}var Xd="cost unavailable";function Ds(n){let r=n.costUsd!==void 0?Jd(n.costUsd):Xd,e=n.model?`model ${n.model}`:void 0,t=`${Ir(n.inputTokens)} input tokens`,i=`${Ir(n.outputTokens)} output tokens`;return{text:[`${Fs(n.inputTokens)} in`,`${Fs(n.outputTokens)} out`,r].filter(Boolean).join(" \xB7 "),label:`Cost: ${[t,i,r,e].filter(Boolean).join(", ")}`,title:[`Input ${Ir(n.inputTokens)} tokens`,`output ${Ir(n.outputTokens)} tokens`,r,e].filter(Boolean).join(" \xB7 ")}}var Zd={completed:"\u2713",in_progress:"\u25D0",pending:"\u25CB",blocked:"!",unfinished:"\u25CC"},el=n=>{switch(Hi(n)){case"check":return Oe();case"sync":return ut();case"cross":return kr();default:return ct()}};function tl(n){return n.disposition==="unconfirmed"?"Unconfirmed tool outcome":n.currentUnavailable?"Recorded outcome; current page or draft unavailable":n.branch?"Current base page unavailable":"Recorded outcome; the page was not named"}var de=class extends P{constructor(){super(...arguments);this.showLocalLogAction=!1;this.tab="details";this.steerText="";this.steerPending=!1;this.transcriptAsked=!1;this.loadingMore=!1;this.controlPending=!1}static{this.styles=[B,ze,ie,M`
      :host {
        padding: 12px 20px 40px;
      }
      h1 {
        font-size: 1.5em;
        margin: 8px 0;
      }
      h2 {
        font-size: 1em;
        margin: 0 0 8px;
      }
      section {
        margin-top: 20px;
      }
      .skill-revision {
        overflow-wrap: anywhere;
      }
      header,
      .meta,
      .trace,
      .controls {
        display: flex;
        align-items: center;
        gap: 8px;
        flex-wrap: wrap;
      }
      .meta {
        color: var(--escurel-muted);
      }
      .controls {
        margin-left: auto;
      }
      .run-control {
        color: var(--vscode-button-secondaryForeground);
        background: var(--vscode-button-secondaryBackground);
        border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
        padding: 4px 10px;
        cursor: pointer;
      }
      .run-control:hover:not([aria-disabled='true']) {
        background: var(--vscode-button-secondaryHoverBackground);
      }
      .run-control.primary {
        color: var(--vscode-button-foreground);
        background: var(--vscode-button-background);
      }
      .run-control.primary:hover:not([aria-disabled='true']) {
        background: var(--vscode-button-hoverBackground);
      }
      .run-control:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }
      .run-control[aria-disabled='true'] {
        opacity: 0.55;
        cursor: not-allowed;
      }
      .control-hint {
        flex-basis: 100%;
        margin: 0;
        text-align: right;
        font-size: 0.9em;
        color: var(--escurel-muted);
      }
      /* An outlined chip on the page's own background: the badge fill made green text about 2.5:1 in
         light themes. The colour is mixed with the foreground so it stays legible in every theme, and
         an icon (a shape per state) says it without colour. */
      .status-chip {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        background: transparent;
        border: 1px solid currentColor;
        color: color-mix(in srgb, var(--escurel-run) 60%, var(--vscode-foreground));
      }
      .status-chip.failed {
        color: color-mix(in srgb, var(--escurel-run-failed) 70%, var(--vscode-foreground));
      }
      .status-chip.neutral {
        color: var(--vscode-foreground);
      }
      .copy-run {
        background: none;
        border: 0;
        padding: 0;
        font: inherit;
        cursor: pointer;
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
      }
      .copy-run:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }
      .link,
      .jump,
      .copy-trace {
        /* Buttons that read as the links they are, not as boxed default buttons. */
        background: none;
        border: 0;
        padding: 0;
        font: inherit;
        cursor: pointer;
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
      }
      .link:focus-visible,
      .jump:focus-visible,
      .copy-trace:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }
      .link:hover,
      .jump:hover,
      .copy-trace:hover {
        color: var(--vscode-textLink-activeForeground);
      }
      .attempt,
      .plan-step,
      .tool-call {
        padding: 6px 0;
        border-bottom: 1px solid var(--escurel-border);
      }
      .tool-call summary {
        display: flex;
        flex-wrap: wrap;
        gap: 6px 10px;
        align-items: baseline;
        cursor: pointer;
      }
      .tool-call summary:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }
      .call-seq {
        min-width: 1.5em;
        opacity: 0.7;
      }
      .call-tool {
        font-weight: 600;
      }
      .call-duration,
      .call-offset {
        opacity: 0.8;
      }
      .call-bar {
        position: relative;
        flex: 1 1 100%;
        height: 6px;
        background: var(--escurel-border);
        border-radius: 2px;
      }
      .call-bar > span {
        position: absolute;
        top: 0;
        height: 100%;
        min-width: 4px;
        background: var(--vscode-progressBar-background, currentColor);
        border-radius: 2px;
      }
      .trace-same-time {
        margin: 4px 0 6px;
        color: var(--vscode-descriptionForeground);
        font-size: 12px;
      }
      .trace-axis {
        position: relative;
        height: 1.6em;
        margin: 0 0 2px;
        border-bottom: 1px solid var(--escurel-border);
        font-size: 0.8em;
        color: var(--escurel-muted);
      }
      .trace-axis .tick,
      .trace-axis .axis-end {
        position: absolute;
        bottom: 2px;
        white-space: nowrap;
        transform: translateX(-50%);
      }
      .trace-axis .tick.first {
        transform: none;
      }
      .trace-axis .tick::after {
        content: '';
        position: absolute;
        left: 50%;
        bottom: -3px;
        height: 3px;
        border-left: 1px solid var(--escurel-border);
      }
      .trace-axis .tick.first::after {
        left: 0;
      }
      .trace-axis .axis-end {
        right: 0;
        left: auto;
        transform: none;
      }
      .tool-call.failed .call-bar > span {
        background: var(--vscode-errorForeground);
      }
      .call-sizes {
        margin: 4px 0 0 1.5em;
        opacity: 0.8;
      }
      .call-detail {
        margin: 6px 0 2px 1.5em;
      }
      .call-detail-label {
        color: var(--escurel-muted);
        font-size: 0.85em;
        margin-top: 4px;
      }
      .call-detail-text {
        margin: 2px 0 0;
        padding: 4px 8px;
        max-height: 14em;
        overflow: auto;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        font-family: var(--vscode-editor-font-family, monospace);
        font-size: 0.9em;
        background: var(--vscode-textCodeBlock-background);
        border-radius: 2px;
      }
      button.open-produced {
        margin: 4px 0;
      }
      .attempt-line {
        display: flex;
        flex-wrap: wrap;
        gap: 6px;
        align-items: baseline;
      }
      .attempt-error,
      .error,
      .call-error {
        color: var(--vscode-errorForeground);
      }
      .attempt-error {
        margin-top: 4px;
      }
      .plan-list {
        display: flex;
        flex-direction: column;
        gap: 6px;
      }
      .plan-step {
        display: flex;
        align-items: baseline;
        gap: 8px;
        padding: 7px 10px;
        border: 1px solid var(--escurel-border);
        border-radius: 6px;
        background: var(--vscode-editorWidget-background, rgba(15, 23, 42, 0.02));
      }
      .plan-step.blocked {
        color: var(--vscode-editorWarning-foreground);
        border-color: color-mix(in srgb, var(--vscode-editorWarning-foreground) 45%, var(--escurel-border));
        font-weight: 600;
      }
      .plan-step .glyph {
        width: 1.2em;
        text-align: center;
        flex-shrink: 0;
      }
      .plan-step .step-text {
        flex: 1;
        min-width: 0;
      }
      .plan-step .step-status {
        font-size: 0.8em;
        padding: 1px 7px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        color: var(--escurel-muted);
        white-space: nowrap;
        flex-shrink: 0;
      }
      .plan-step.blocked .step-status {
        color: inherit;
        border-color: currentColor;
      }
      .plan-step.unfinished {
        color: var(--escurel-muted);
      }
      .plan-note {
        margin-top: 10px;
        padding: 10px 14px;
        border-left: 3px solid var(--vscode-button-background, #0B4F4A);
        border-radius: 0 6px 6px 0;
        background: color-mix(in srgb, var(--vscode-button-background, #0B4F4A) 5%, transparent);
        line-height: 1.5;
      }
      .run-id {
        color: var(--escurel-muted);
        font-size: 0.8em;
        font-weight: normal;
      }
      .summary-card {
        padding: 14px 18px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-editorWidget-background, #FFFFFF);
        line-height: 1.55;
      }
      .summary-card > :first-child,
      .plan-note > :first-child {
        margin-top: 0;
      }
      .summary-card > :last-child,
      .plan-note > :last-child {
        margin-bottom: 0;
      }
      .failure-banner {
        margin: 8px 0 0;
        padding: 8px 12px;
        border: 1px solid var(--vscode-errorForeground);
        border-left-width: 4px;
        border-radius: 2px;
        overflow-wrap: anywhere;
      }
      .failure-banner strong {
        color: var(--vscode-errorForeground);
      }
      .timeline-note {
        margin: 0 0 4px;
        font-size: 0.85em;
        color: var(--escurel-muted);
      }
      .status-message {
        padding: 24px 0;
      }
      .cost-chip {
        background: transparent;
        border: 1px solid var(--escurel-border);
        color: var(--vscode-foreground);
        font-variant-numeric: tabular-nums;
      }
      .tabs {
        display: flex;
        gap: 2px;
        margin-top: 20px;
        border-bottom: 1px solid var(--escurel-border);
      }
      .tabs [role='tab'] {
        font: inherit;
        background: none;
        color: var(--escurel-muted);
        border: 0;
        border-bottom: 2px solid transparent;
        padding: 4px 12px;
        cursor: pointer;
      }
      .tabs [role='tab'][aria-selected='true'] {
        color: var(--vscode-foreground);
        border-bottom-color: var(--vscode-focusBorder);
      }
      .tabs [role='tab']:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: -2px;
      }
      [role='tabpanel'] {
        padding-top: 4px;
      }
      [role='tabpanel'] > section:first-child {
        margin-top: 12px;
      }
      .steer {
        margin-top: 16px;
        padding: 8px 12px;
        border: 1px solid var(--escurel-border);
        border-left: 4px solid var(--escurel-run);
        border-radius: 2px;
      }
      .steer label {
        display: block;
        font-weight: 600;
        margin-bottom: 4px;
      }
      .steer-hint,
      .steer-unknown,
      .steer-unavailable,
      .steer-count {
        margin: 2px 0;
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      .steer textarea {
        box-sizing: border-box;
        width: 100%;
        min-height: 3.5em;
        font: inherit;
        color: var(--vscode-input-foreground);
        background: var(--vscode-input-background);
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        padding: 4px 6px;
        resize: vertical;
      }
      .steer textarea:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
      }
      .steer textarea[aria-invalid='true'] {
        border-color: var(--vscode-inputValidation-errorBorder, var(--vscode-errorForeground));
      }
      .steer-row {
        display: flex;
        align-items: center;
        gap: 8px;
        flex-wrap: wrap;
        margin-top: 4px;
      }
      .steer-send {
        color: var(--vscode-button-foreground);
        background: var(--vscode-button-background);
        border: 1px solid var(--vscode-button-border, transparent);
        padding: 4px 10px;
        cursor: pointer;
      }
      .steer-send:hover:not([aria-disabled='true']) {
        background: var(--vscode-button-hoverBackground);
      }
      .steer-send:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }
      .steer-send[aria-disabled='true'] {
        opacity: 0.55;
        cursor: not-allowed;
      }
      .steer-problem,
      .steer-reply.failed {
        color: var(--vscode-errorForeground);
      }
      .injection {
        padding: 6px 0;
        border-bottom: 1px solid var(--escurel-border);
      }
      .injection-meta {
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      .injection-text {
        margin: 2px 0 0;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        font: inherit;
      }
      .reconnect,
      .load-more {
        color: var(--vscode-button-foreground);
        background: var(--vscode-button-background);
      }
      .reconnect:hover,
      .load-more:hover {
        background: var(--vscode-button-hoverBackground);
      }
    `]}willUpdate(e){if(e.has("view")){this.loadingMore=!1,this.confirming=void 0,this.releaseControls();let t=this.view?.runId;t&&t!==this.lastRunId&&(this.lastRunId=t,this.transcriptAsked=!1),this.transcriptAsked&&this.transcript?.status==="pending"&&this.view&&this.view.status!=="running"&&this.send({type:"load-transcript"})}e.has("steerReply")&&this.steerReply&&(this.steerPending=!1,this.steerReply.sent&&(this.steerText=""))}retryTranscript(){this.transcriptAsked=!0,this.transcript={status:"loading"},this.send({type:"load-transcript"})}openTab(e,t=!1){this.tab=e,e==="transcript"&&!this.transcriptAsked&&(this.transcriptAsked=!0,this.transcript={status:"loading"},this.send({type:"load-transcript"})),t&&this.updateComplete.then(()=>this.renderRoot.querySelector(`#tab-${e}`)?.focus())}onTabKey(e){let t=e.key==="ArrowRight"||e.key==="ArrowLeft"?this.tab==="details"?"transcript":"details":e.key==="Home"?"details":e.key==="End"?"transcript":void 0;t&&(e.preventDefault(),this.openTab(t,!0))}sendSteer(){if(this.steerPending)return;let e=It(this.steerText);this.steerProblem=e,!e&&(this.steerPending=!0,this.steerReply=void 0,this.send({type:"steer",text:this.steerText}))}heldBySection(e){let t=e.heldBy;if(!t)return c;let i=en(t.until);return o`<div data-testid="run-held-by">
      Taken by
      ${t.runtime===void 0?"a runtime (an admin sees which)":t.pageId?o`runtime
                <button
                  class="link"
                  title=${`Open ${t.pageId}`}
                  @click=${()=>this.send({type:"open-page",pageId:t.pageId})}
                >
                  ${t.runtime}
                </button>`:o`runtime ${t.runtime}`}
      ${i?o`· lease until ${i}`:c}
    </div>`}steerSection(e){let t=e.steer;if(!t||e.status!=="running")return c;if(!t.available)return o`<section class="steer" aria-label="Steer this run">
        <p class="steer-unavailable">${t.reason}</p>
      </section>`;let i=new TextEncoder().encode(this.steerText).length;return o`<section class="steer" aria-label="Steer this run">
      <label for="steer-text">Steer this run</label>
      <p class="steer-hint" id="steer-hint">
        The agent reads your message as its next turn, without starting over. Ctrl+Enter sends.
      </p>
      ${t.hint?o`<p class="steer-unknown">${t.hint}</p>`:c}
      <textarea
        id="steer-text"
        class="steer-text"
        aria-label="Message for the running agent"
        aria-describedby="steer-hint${this.steerProblem?" steer-problem":""}"
        aria-invalid=${this.steerProblem?"true":c}
        .value=${this.steerText}
        @input=${s=>{this.steerText=s.target.value,this.steerProblem&&(this.steerProblem=It(this.steerText))}}
        @keydown=${s=>{s.key==="Enter"&&(s.ctrlKey||s.metaKey)&&(s.preventDefault(),this.sendSteer())}}
      ></textarea>
      <div class="steer-row">
        <button
          class="steer-send"
          aria-disabled=${this.steerPending?"true":c}
          @click=${()=>this.sendSteer()}
        >
          ${this.steerPending?"Sending\u2026":"Send to the agent"}
        </button>
        <span class="steer-count"
          >${i.toLocaleString("en-US")} / ${Qr.toLocaleString("en-US")}
          bytes</span
        >
        ${this.steerProblem?o`<span class="steer-problem" id="steer-problem" role="alert"
                >${this.steerProblem}</span
              >`:this.steerReply?o`<span
                  class="steer-reply ${this.steerReply.sent?"":"failed"}"
                  role=${this.steerReply.sent?"status":"alert"}
                  >${this.steerReply.message}</span
                >`:c}
      </div>
    </section>`}injectionsSection(e){return e.injections?.length?o`<section aria-label="Messages sent to the run">
      <h2>Messages sent to the run</h2>
      ${e.injections.map(t=>o`<div class="injection">
            <div class="injection-meta">
              #${t.n}${t.requestedBy?o` · from ${t.requestedBy}`:c}${t.at?o` · ${re(t.at)}`:c}
            </div>
            <pre class="injection-text">${t.text}</pre>
          </div>`)}
    </section>`:c}disconnectedCallback(){clearTimeout(this.pendingTimer),super.disconnectedCallback()}releaseControls(){clearTimeout(this.pendingTimer),this.controlPending=!1}axis(e){let t=Es(e.calls,e.startedAt);if(!t){let i=Is(e.calls);return i?o`<p class="trace-same-time">${i}</p>`:c}return o`<div class="trace-axis" aria-hidden="true">
      ${t.ticks.map((i,s)=>o`<span class="tick ${s===0?"first":""}" ${me({left:`${i.percent}%`})}
            >${i.label}</span
          >`)}
      <span class="axis-end">${t.endLabel}</span>
    </div>`}onControl(e,t){if(!(!t.enabled||this.controlPending)){if(He(t.action)&&this.confirming!==t.action){this.confirming=t.action;return}this.confirming=void 0,this.controlPending=!0,clearTimeout(this.pendingTimer),this.pendingTimer=setTimeout(()=>this.releaseControls(),5e3),t.action==="fix-skill"&&e.skill?this.send({type:"view-skill",skill:e.skill}):this.send({type:"run-control",action:t.action,runId:e.runId})}}loadMore(e){this.loadingMore||(this.loadingMore=!0,this.requestUpdate(),this.send({type:"load-more-calls",after:e}))}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}controlHint(e){let t=(e.controls??[]).find(i=>!i.enabled&&i.disabledReason)?.disabledReason;return t?o`<p class="control-hint" id="control-hint">${t}</p>`:c}render(){if(this.error)return o`
        <div class="status-message error" role="alert">
          ${this.error.message}
          ${this.error.canReconnect?o`<button class="reconnect" @click=${()=>this.send({type:"refresh"})}>
                  Reconnect
                </button>`:o`<span>Close this panel and open the run again.</span>`}
        </div>
      `;let e=this.view;return e?o`
      <header>
        <h1>${Tr(e).title}</h1>
        <span class="chip status-chip ${e.tone}"
          >${el(e.status)}${ye(e.status)}</span
        >
        ${e.usage?(()=>{let t=Ds(e.usage);return o`<span
                  class="chip cost-chip"
                  aria-label=${t.label}
                  title=${t.title}
                  >${t.text}</span
                >`})():c}
        ${(e.controls??[]).length>0?o`<div class="controls" role="group" aria-label="Run controls">
                ${(e.controls??[]).map(t=>o`
                    <button
                      class="run-control ${t.action==="approve"?"primary":""}"
                      aria-disabled=${!t.enabled||this.controlPending?"true":c}
                      title=${t.disabledReason??t.hint??""}
                      aria-describedby=${!t.enabled&&t.disabledReason?"control-hint":c}
                      @click=${()=>this.onControl(e,t)}
                    >
                      ${t.label}
                    </button>
                  `)}
              </div>`:c}
        ${this.controlHint(e)}
        ${this.confirming&&He(this.confirming)?_e(He(this.confirming),()=>{let t=(e.controls??[]).find(i=>i.action===this.confirming);t&&this.onControl(e,t)},()=>this.confirming=void 0):c}
      </header>
      ${e.failure?o`<div class="failure-banner" role="alert">
              <strong>${e.status==="dead_letter"?"Gave up:":"Failed:"}</strong>
              ${e.failure}
            </div>`:c}
      <div class="meta">
        <span data-testid="run-runner-meta" title=${e.runnerId??""}>${zi(e)}</span>
        ${e.skill?o`<button
                class="jump view-skill"
                @click=${()=>this.send({type:"view-skill",skill:e.skill})}
              >
                View skill: ${e.skill}
              </button>`:c}
        <button
          class="jump open-thread"
          @click=${()=>this.send({type:"open-thread",rootEventId:""})}
        >
          Open thread
        </button>
        <button
          class="copy-run"
          title=${e.runId}
          @click=${()=>this.send({type:"copy-run-id"})}
        >
          Copy run id
        </button>
      </div>
      <section class="skill-revision" aria-label="Skill used">
        <strong>Skill used</strong>
        ${e.skillRevision?o`<p>
                ${e.skillRevision.pageId} ·
                ${e.skillRevision.version??"Version unavailable"}<br />SHA-256:
                ${e.skillRevision.sha256}
              </p>`:c}
        ${e.skillChanged?o`<p>Skill has changed since this run.</p>`:c}
        ${e.skillRevisionUnavailable?o`<p>${e.skillRevisionUnavailable}</p>`:e.skillRevision?c:o`<p class="muted">Skill version was not recorded for this run.</p>`}
        ${e.skillImprovement?.available?o`<button class="jump propose-improvement" @click=${()=>this.send({type:"propose-skill-improvement"})}>Propose skill improvement</button>`:e.skillImprovement?o`<p>${e.skillImprovement.reason}</p>`:c}
      </section>
      ${e.traceId?o`<div class="trace">
              Trace id ${e.traceId}
              <button
                class="copy-trace"
                title=${e.traceId}
                @click=${()=>this.send({type:"copy-trace-id",traceId:e.traceId})}
              >
                Copy trace id
              </button>
            </div>`:c}
      ${e.targetPageId?o`<div>
              Worked on
              <button
                class="link"
                title=${`Open ${e.targetPageId}`}
                @click=${()=>this.send({type:"open-page",pageId:e.targetPageId})}
              >
                ${W(e.targetPageId)}
              </button>
            </div>`:c}
      ${this.heldBySection(e)}
      ${e.producedPageId?o`<div>
              <button
                class="link open-produced"
                @click=${()=>this.send({type:"open-produced"})}
              >
                Open what this run produced
              </button>
            </div>`:c}
      ${this.outputsSection(e)} ${this.steerSection(e)}
      <div
        class="tabs"
        role="tablist"
        aria-label="Run"
        @keydown=${t=>this.onTabKey(t)}
      >
        ${["details","transcript"].map(t=>o`<button
              role="tab"
              id="tab-${t}"
              aria-controls="panel-${t}"
              aria-selected=${this.tab===t?"true":"false"}
              tabindex=${this.tab===t?"0":"-1"}
              @click=${()=>this.openTab(t)}
            >
              ${t==="details"?"Details":"Transcript"}
            </button>`)}
      </div>
      ${this.tab==="transcript"?o`<div role="tabpanel" id="panel-transcript" aria-labelledby="tab-transcript">
              <escurel-run-transcript
                .state=${this.transcript}
                .runId=${e.runId}
                .showLocalLogAction=${this.showLocalLogAction}
                @escurel-transcript-retry=${()=>this.retryTranscript()}
              ></escurel-run-transcript>
            </div>`:this.detailsPanel(e)}
    `:o`<div class="status-message" role="status">Loading run…</div>`}outputsSection(e){let t=new Set,i=[...e.calls].reverse().filter(p=>{let h=p.output;return h?!h.draftId||h.disposition==="unconfirmed"?!0:t.has(h.draftId)?!1:(t.add(h.draftId),!0):!1}).reverse(),s=i.filter(p=>p.output?.disposition==="committed").length,a=i.filter(p=>p.output?.disposition==="proposed"&&!p.output.currentUnavailable).length,d=i.filter(p=>p.output?.disposition==="discarded").length,l=i.filter(p=>p.output?.disposition==="unconfirmed").length;return e.status.trim().toLowerCase()==="planned"&&i.length===0?c:o`<section class="outputs" aria-label="Outputs">
      <h2>Outputs</h2>
      <p>
        ${i.length?o`Recorded: ${s} committed ${s===1?"change":"changes"};
              ${a} ${a===1?"draft":"drafts"} awaiting review; ${d}
              discarded; ${l} unconfirmed`:"No recorded outputs \u2014 outcome unknown"}
      </p>
      ${i.map(p=>o`<div>
            ${p.output.disposition} ·
            ${p.output.draftId||(p.output.branch?p.output.basePageId:p.output.pageId)?o`<button
                    class="link output-link"
                    @click=${()=>this.send({type:"open-output",seq:p.seq})}
                  >
                    ${p.output.draftId?"Review":p.output.branch?"Open current base page":"Open current page"}
                    ${W((p.output.branch?p.output.basePageId:p.output.pageId)??p.output.draftId)}
                  </button>`:tl(p.output)}
            ${p.output.branch?o`<span>Overlay: ${p.output.pageId} (${p.output.branch})</span>`:c}
            ${p.output.version?o`<span> @ ${p.output.version}</span>`:c}
          </div>`)}
      <p>
        Coverage is partial: missing or expired records mean unknown, never no changes.
        ${e.nextAfter!==null?"More call pages remain; load more in Details.":""}
        Cancellation does not undo committed changes.
      </p>
      <p>
        Use Review for drafts or open the page to prepare a correction. An automatic correction is
        unavailable without the original base and exact proposed content.
      </p>
    </section>`}detailsPanel(e){return o`<div role="tabpanel" id="panel-details" aria-labelledby="tab-details">
      ${e.summary?o`<section aria-label="Summary">
              <h2>${e.status==="planned"?"Plan Summary":"Summary"}</h2>
              <div class="md summary-card">${G(e.summary)}</div>
            </section>`:c}
      <section aria-label="Plan">
        <h2>Plan</h2>
        ${e.plan.length?o`<div class="plan-list">
                ${e.plan.map(t=>{let i=Ms(t.status,e.status);return o`
                    <div class="plan-step ${i}">
                      <span class="glyph" aria-hidden="true">${Zd[i]}</span
                      ><span class="step-text">${t.step}</span
                      ><span class="step-status"
                        >${i==="unfinished"?"not finished":i.replace("_"," ")}</span
                      >
                    </div>
                  `})}
              </div>`:o`<p class="muted">${Ni(e.status)}</p>`}
        ${e.planNote?o`<div class="md plan-note">${G(e.planNote)}</div>`:c}
      </section>
      <section aria-label="What the agent did">
        <h2>What the agent did</h2>
        ${e.calls.length?o`<p class="timeline-note">
                Each bar shows when a step ran and how long it took. ${Ss(e.calls)}
              </p>`:c}
        ${this.axis(e)}
        ${e.calls.length?Cs(e.calls,e.startedAt).map(t=>o`
                  <details class="tool-call ${t.failed?"failed":""}">
                    <summary>
                      <span class="call-seq" title=${`Gateway record #${t.seq}`}>${t.ordinal}</span>
                      <span class="call-tool" title=${t.tool}>${t.label}</span>
                      <span class="call-outcome ${t.failed?"call-error":""}"
                        >${t.failed?"\u2715 ":"\u2713 "}${t.outcome}${t.detail?o` · ${t.detail}`:c}</span
                      >
                      <span class="call-duration">${t.duration}</span>
                      ${t.offset?o`<span class="call-offset">${t.offset}</span>`:c}
                      <span class="call-bar" aria-hidden="true"
                        ><span ${me({left:`${t.leftPercent}%`,width:`${t.widthPercent}%`})}></span
                      ></span>
                    </summary>
                    <div class="call-sizes">${t.sizes}</div>
                    ${t.args||t.result?o`<div class="call-detail">
                            ${t.args?o`<div class="call-detail-label">Asked</div>
                                    <pre class="call-detail-text">${t.args}</pre>`:c}
                            ${t.result?o`<div class="call-detail-label">
                                      ${t.failed?"Failed with":"Got back"}
                                    </div>
                                    <pre class="call-detail-text">${t.result}</pre>`:c}
                          </div>`:c}
                  </details>
                `):e.toolCallCount&&e.toolCallCount>0?o`<p class="calls-unavailable">
                  The agent made ${e.toolCallCount} calls; the details are not available for this
                  run
                </p>`:o`<p class="muted">The agent has not reported any steps.</p>`}
        ${typeof e.nextAfter=="number"?o`<button class="load-more" ?disabled=${this.loadingMore} @click=${()=>this.loadMore(e.nextAfter)}>Load more</button>`:c}
      </section>
      ${this.injectionsSection(e)}
      <section aria-label="Attempts">
        <h2>Attempts</h2>
        ${e.attempts.length?e.attempts.map(t=>o`
                  <div class="attempt">
                    <div class="attempt-line">
                      <strong>#${t.n}</strong
                      ><span
                        >${re(t.startedAt)||"\u2014"} →
                        ${re(t.endedAt)||"\u2014"}</span
                      ><span>· ${pr(t.startedAt,t.endedAt)||"\u2014"}</span
                      ><span>· ${t.outcome}</span>
                    </div>
                    ${t.error?o`<div class="attempt-error">${t.error}</div>`:c}
                  </div>
                `):o`<p class="muted">${Oi(e.status)}</p>`}
      </section>
    </div>`}};g([k({attribute:!1})],de.prototype,"view",2),g([k({attribute:!1})],de.prototype,"error",2),g([k({attribute:!1})],de.prototype,"transcript",2),g([k({attribute:!1})],de.prototype,"steerReply",2),g([k({type:Boolean})],de.prototype,"showLocalLogAction",2),g([m()],de.prototype,"tab",2),g([m()],de.prototype,"steerText",2),g([m()],de.prototype,"steerProblem",2),g([m()],de.prototype,"steerPending",2),g([m()],de.prototype,"controlPending",2),g([m()],de.prototype,"confirming",2);customElements.define("escurel-run-detail",de);var rl={event:Y`<path d="M9 1.5 3.5 9H8l-1 5.5L12.5 7H8z" />`,cascade:Y`<path d="M3 2.5v4.5a2.5 2.5 0 0 0 2.5 2.5H12" /><path d="m9.5 7 2.5 2.5-2.5 2.5" />`,run:Y`<circle cx="8" cy="8" r="6" /><path d="M6.8 5.6v4.8L10.6 8z" />`,changeset:Y`<circle cx="4.5" cy="3.5" r="1.5" /><circle cx="4.5" cy="12.5" r="1.5" /><circle cx="11.5" cy="12.5" r="1.5" /><path d="M4.5 5v6M11.5 11V6.5A2 2 0 0 0 9.5 4.5H7.5" />`,page:Y`<path d="M4 1.5h5l3 3v10H4z" /><path d="M9 1.5v3h3M6 8h4M6 10.5h4" />`};function Ls(n){return Y`<svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">${rl[n]}</svg>`}function Bs(){return Y`<svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><circle cx="8" cy="5" r="2.6" /><path d="M2.8 14c.6-3 2.7-4.4 5.2-4.4s4.6 1.4 5.2 4.4" /></svg>`}var Vg=.4,Wg=2.5;function zs(n){return Math.min(2.5,Math.max(.4,n))}function yn(n,r,e){let t=zs(e);if(n.zoom===0)return{x:n.x,y:n.y,zoom:t};let i=t/n.zoom;return{x:r.x-(r.x-n.x)*i,y:r.y-(r.y-n.y)*i,zoom:t}}function Os(n,r,e=0,t=2.5){if(n.width<=0||n.height<=0||r.width<=0||r.height<=0)return{x:0,y:0,zoom:1};let i=Math.max(1,r.width-e*2),s=Math.max(1,r.height-e*2),a=i/n.width,d=s/n.height,l=Math.min(t,zs(Math.min(a,d))),p=n.width*l,h=n.height*l;return{x:(r.width-p)/2,y:(r.height-h)/2,zoom:l}}function Ns(n,r,e,t=0){let i=r.x*n.zoom+n.x,s=(r.x+r.width)*n.zoom+n.x,a=r.y*n.zoom+n.y,d=(r.y+r.height)*n.zoom+n.y,l=t,p=e.width-t,h=t,u=e.height-t,v=n.x,f=n.y;return i<l?v=n.x+(l-i):s>p&&(v=n.x-(s-p)),a<h?f=n.y+(h-a):d>u&&(f=n.y-(d-u)),{x:v,y:f,zoom:n.zoom}}function Hs(n,r){let e;n.kind==="run"?e="run":n.kind==="changeset"?e="changeset":n.kind==="draft"?e="page":e=n.id===r?"event":"cascade";let t=e==="page"?n.skill:e==="run"&&n.pageId?`on ${W(n.pageId,n.skill)}`:void 0;return{type:e,label:e,icon:e,accent:e,...t?{qualifier:t}:{}}}var nl=new Set(["promoted","discarded"]);function qs(n,r,e){if(n==="changeset"&&r==="open")return{reason:"review",text:"Review changes"};if(n==="draft"&&r==="open"&&!e)return{reason:"review",text:"Review changes"};if(n==="run"){if(r==="planned")return{reason:"approve-plan",text:"Approve the plan"};if(r==="failed")return{reason:"failed",text:"Run failed"};if(r==="dead_letter")return{reason:"failed",text:"Run dead-lettered"};if(r==="awaiting_human")return{reason:"ask-human",text:"Waiting for your answer"}}}function Vs(n,r){return r===null?"normal":n==="event"?r==="processed"?"compact":"normal":n==="run"?r==="processed"||r==="cancelled"?"compact":"normal":nl.has(r)?"compact":"normal"}function zt(n){switch(n){case"processed":return{text:"done",icon:"check"};case"promoted":return{text:"applied",icon:"check"};case"approved":return{text:"approved",icon:"check"};case"inbox":return{text:"waiting",icon:"clock"};case"open":return{text:"open",icon:"clock"};case"planned":return{text:"plan ready",icon:"clock"};case"running":return{text:"running",icon:"sync"};case"failed":return{text:"failed",icon:"cross"};case"dead_letter":return{text:"gave up",icon:"cross"};case"cancelled":return{text:"cancelled",icon:"cross"};case"discarded":return{text:"discarded",icon:"cross"};default:return{text:n.replaceAll("_"," "),icon:"none"}}}function Ws(n){switch(n){case"processed":case"promoted":case"approved":return"ok";case"failed":case"dead_letter":case"cancelled":case"discarded":return"bad";case"inbox":case"open":case"planned":case"running":return"wait";default:return"neutral"}}var js=n=>n<.85;function il(n){let r=n.lanes.map(t=>t.y).sort((t,i)=>t-i),e=t=>{let i=0;return r.forEach((s,a)=>{t.y+t.height/2>=s&&(i=a)}),i};return n.nodes.filter(t=>!t.hidden).map(t=>({n:t,lane:e(t)})).sort((t,i)=>t.lane-i.lane||t.n.x-i.n.x||t.n.y-i.n.y).map(t=>t.n)}function Us(n,r){let e=il(r);if(e.length===0)return;let t=new Map(n.nodes.map(a=>[a.id,a])),i=e.find(a=>t.get(a.id)?.needsYou);return i?i.id:(e.find(a=>a.id===n.rootEventId)??e[0])?.id}var wn=(n,r,e)=>Math.min(e,Math.max(r,n)),kn=24;function Gs(n,r,e){let{width:t,height:i}=n.bounds,s=t>e.width,a=e.height>0&&i>e.height,d=r?n.nodes.find(u=>u.id===r):void 0;if(!d||!s&&!a)return{x:0,y:0,zoom:1};let l=0;if(s){let u=n.nodes.filter(y=>!y.hidden&&y.x<d.x).reduce((y,w)=>y===void 0||w.x>y?w.x:y,void 0),v=d.x-kn,f=u!==void 0?u-kn:void 0,x=f!==void 0&&d.x+d.width+kn-f<=e.width;l=wn(-(x?f:v),e.width-t,0)}let p=d.y+d.height/2,h=a?wn(e.height/2-p,e.height-i,0):0;return{x:l,y:h,zoom:1}}function Ks(n,r,e){let t=(i,s,a)=>{let d=i*n.zoom;if(s<=0||d<=s)return;let l=s/d;return{size:l,pos:wn(-a/d,0,1-l)}};return{h:t(r.width,e.width,n.x),v:t(r.height,e.height,n.y)}}function Qs(n,r,e){if(e<=0)return 0;let t=new Set(n.nodes.filter(s=>!s.hidden).map(s=>s.x)),i=0;for(let s of t)s*r.zoom+r.x>=e&&(i+=1);return i}var al=40,le=class extends P{constructor(){super(...arguments);this.clock=()=>new Date;this.focusedNodeId="";this.selectedNodeId="";this.hoveredNodeId="";this.viewport={x:0,y:0,zoom:1};this.isPanning=!1;this.firstViewApplied=!1;this.areaSize={width:0,height:0};this.panStart={x:0,y:0};this.viewportStart={x:0,y:0}}static{this.styles=[B,M`
      :host {
        display: flex;
        flex-direction: column;
        width: 100%;
        height: 100%;
        overflow: hidden;
        position: relative;
        background: var(--vscode-editor-background);
      }
      .toolbar {
        display: flex;
        align-items: center;
        gap: 8px;
        padding: 6px 12px;
        background: var(--vscode-editorWidget-background, var(--vscode-editor-background));
        border-bottom: 1px solid var(--escurel-border);
        flex-shrink: 0;
        z-index: 10;
      }
      .toolbar button {
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground, var(--vscode-foreground));
        border: 1px solid var(--vscode-button-border, transparent);
        border-radius: 2px;
        padding: 3px 8px;
        font-size: 0.85em;
        cursor: pointer;
      }
      .toolbar button:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 1px;
      }
      .toolbar button:hover {
        background: var(
          --vscode-button-secondaryHoverBackground,
          var(--vscode-button-hoverBackground)
        );
      }
      .zoom-level {
        font-size: 0.85em;
        color: var(--escurel-muted);
        min-width: 44px;
        text-align: center;
      }
      .zoom-hint {
        font-size: 0.85em;
        color: var(--escurel-muted);
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        padding: 0 6px;
        text-transform: uppercase;
        letter-spacing: 0.04em;
      }
      /* The icon of a state chip: small, inline with the word, never taller than the chip. */
      .card .chip {
        display: inline-flex;
        align-items: center;
        gap: 3px;
        line-height: 1.5;
      }
      /* The fill of a badge (a strong teal in the calm theme) made every state look alike. A chip is an
         outline in the colour of what it says, mixed with the foreground so it stays readable on any
         card: finished is green, pending is amber, gone wrong is red. The icon and the word say it too. */
      .card .chip.state-ok,
      .card .chip.state-wait,
      .card .chip.state-bad,
      .card .chip.state-neutral {
        background: transparent;
        border: 1px solid currentColor;
      }
      .card .chip.state-ok {
        color: color-mix(in srgb, var(--vscode-charts-green) 60%, var(--vscode-foreground));
      }
      .card .chip.state-wait {
        color: color-mix(
          in srgb,
          var(--vscode-editorWarning-foreground, var(--vscode-charts-orange)) 70%,
          var(--vscode-foreground)
        );
      }
      .card .chip.state-bad {
        color: color-mix(in srgb, var(--vscode-errorForeground) 70%, var(--vscode-foreground));
      }
      .card .chip.state-neutral {
        color: var(--vscode-foreground);
      }
      .card .chip svg {
        flex: none;
        width: 10px;
        height: 10px;
      }
      /* More stages lie beyond the right edge: a fade and a chip that brings them in. */
      .edge-fade {
        position: absolute;
        top: 0;
        right: 0;
        bottom: 8px;
        width: 56px;
        z-index: 5;
        pointer-events: none;
        background: linear-gradient(to right, transparent, var(--vscode-editor-background));
      }
      button.edge-more {
        position: absolute;
        z-index: 7;
        right: 18px;
        bottom: 20px;
        padding: 4px 10px;
        font: inherit;
        font-size: 0.85em;
        color: var(--vscode-button-secondaryForeground);
        background: var(--vscode-button-secondaryBackground);
        border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
        border-radius: 11px;
        cursor: pointer;
      }
      button.edge-more:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
        outline-offset: 1px;
      }
      .scroll-track {
        position: absolute;
        z-index: 6;
        background: color-mix(
          in srgb,
          var(--vscode-scrollbarSlider-background, var(--escurel-muted)) 15%,
          transparent
        );
      }
      .scroll-track.h {
        left: 0;
        right: 0;
        bottom: 0;
        height: 8px;
      }
      .scroll-track.v {
        top: 0;
        right: 0;
        bottom: 0;
        width: 8px;
      }
      .scroll-thumb {
        box-sizing: border-box;
        position: absolute;
        background: var(--vscode-scrollbarSlider-background, var(--escurel-muted));
        border: 1px solid var(--vscode-contrastBorder, transparent);
        border-radius: 4px;
        cursor: grab;
      }
      .scroll-thumb:hover {
        background: var(--vscode-scrollbarSlider-hoverBackground, var(--escurel-muted));
      }
      .scroll-thumb.h {
        top: 0;
        bottom: 0;
      }
      .scroll-thumb.v {
        left: 0;
        right: 0;
      }
      /* Semantic zoom: below 85% a card keeps its icon, type word, title and state chip, and drops
         the body (subtitle, meta, reason, draft list, buttons). The words are COUNTER-SCALED: the
         canvas shrinks by --zoom, so their font is divided by it and they render at about 10.5px
         whatever the zoom. The box keeps its size, so wires and positions do not move; the full
         text stays in the tooltip and the accessible name. A title that does not fit is cut with an
         ellipsis, never over a neighbour. */
      .low-zoom .card,
      .low-zoom .card.compact {
        --lz: calc(10.5px / var(--zoom, 0.5));
        justify-content: center;
        gap: 0;
        padding-top: 0;
        padding-bottom: 0;
      }
      /* A row never shrinks: squeezed, it clipped its own text while its box still looked inside
         the card. Line height 1 lets two counter-scaled rows fit the smallest card at 40%. */
      .low-zoom .card > * {
        flex-shrink: 0;
      }
      .low-zoom .card .card-subtitle,
      .low-zoom .card .meta-lines,
      .low-zoom .card .needs-reason,
      .low-zoom .card .needs-text,
      .low-zoom .card .changeset-author,
      .low-zoom .card .draft-list,
      .low-zoom .card .gate-actions,
      .low-zoom .card .collapse-toggle {
        display: none;
      }
      .low-zoom .card .card-title,
      .low-zoom .card .type-label,
      .low-zoom .card .chip,
      .low-zoom .card .needs-badge {
        font-size: var(--lz);
        line-height: 1;
      }
      .low-zoom .card .type-icon svg {
        width: var(--lz);
        height: var(--lz);
      }
      .low-zoom .card .chip,
      .low-zoom .card .type-label {
        /* At counter-scaled size a word can be wider than the card: cut it, never spill over. */
        min-width: 0;
        flex: 0 1 auto;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .low-zoom .card .chip {
        padding: 0 calc(var(--lz) * 0.5);
        border-width: 0;
      }
      /* The type word is what the colour and icon stand for, so it keeps its full width; the chip
         (whose full text is in the tooltip) gives way first. */
      .low-zoom .card .type-label {
        flex: 0 0 auto;
      }
      .low-zoom .card .chip {
        flex: 0 1 auto;
        min-width: 0;
      }
      .low-zoom .card .card-header,
      .low-zoom .card .type-line,
      .low-zoom .card .compact-line,
      .low-zoom .card .card-footer,
      .low-zoom .card .needs-row {
        flex-wrap: nowrap;
        margin: 0;
        line-height: 1;
        gap: calc(var(--lz) * 0.4);
        min-width: 0;
        overflow: hidden;
      }
      /* The canvas scales a 2px outline to 0.8px at 40%: the ring that says where the keyboard is
         counter-scales like the words, so it renders at about 2px at any zoom (Chrome floors an outline to whole pixels, hence 2.5). */
      .low-zoom .card:focus-visible {
        outline-width: calc(2.5px / var(--zoom, 0.5));
        outline-offset: calc(1px / var(--zoom, 0.5));
      }
      .low-zoom .card.selected {
        box-shadow: 0 0 0 calc(2px / var(--zoom, 0.5)) var(--vscode-focusBorder);
      }
      .low-zoom .card.needs-you.selected {
        box-shadow:
          0 0 0 calc(3px / var(--zoom, 0.5)) color-mix(in srgb, var(--accent) 24%, transparent),
          0 0 0 calc(5px / var(--zoom, 0.5)) var(--vscode-focusBorder);
      }
      .low-zoom .card .card-title {
        flex: 1;
        min-width: 0;
      }
      .main-split {
        display: flex;
        flex: 1;
        position: relative;
        overflow: hidden;
      }
      .canvas-area {
        flex: 1;
        position: relative;
        overflow: hidden;
        cursor: grab;
      }
      .canvas-area.panning {
        cursor: grabbing;
      }
      .header-pinned-strip {
        position: absolute;
        top: 0;
        left: 0;
        right: 0;
        height: 28px;
        overflow: hidden;
        pointer-events: none;
        z-index: 5;
      }
      .header-transformed-track {
        position: absolute;
        top: 0;
        left: 0;
        height: 100%;
        transform-origin: 0 0;
      }
      .column-header {
        position: absolute;
        top: 6px;
        font-size: 0.85em;
        font-weight: 600;
        text-transform: uppercase;
        letter-spacing: 0.05em;
        color: var(--escurel-muted);
        white-space: nowrap;
        pointer-events: none;
      }
      .transformed-viewport {
        position: absolute;
        top: 0;
        left: 0;
        transform-origin: 0 0;
      }
      .wires-layer {
        position: absolute;
        top: 0;
        left: 0;
        pointer-events: none;
        overflow: visible;
      }
      .wire {
        fill: none;
        /* A line that carries meaning (what led to what) needs 3:1 against the canvas (WCAG 1.4.11). A
           40% tint of the foreground reached only about 2.3:1 on a white canvas, and a theme that sets
           contrastBorder to a pale rule (the calm one did) made the connectors vanish. 70% reads at
           3:1 or better on the light, dark and calm canvases; high contrast keeps its own border. */
        stroke: var(
          --vscode-contrastBorder,
          color-mix(in srgb, var(--vscode-foreground) 70%, var(--vscode-editor-background))
        );
        stroke-width: 1.5px;
      }
      .wire-head {
        fill: var(
          --vscode-contrastBorder,
          color-mix(in srgb, var(--vscode-foreground) 70%, var(--vscode-editor-background))
        );
      }
      .wire-head.emphasised {
        fill: var(--vscode-focusBorder);
      }
      .wire.solid {
        stroke-dasharray: none;
      }
      .wire.promoted {
        stroke-dasharray: 6 3;
      }
      .wire.sent {
        stroke-dasharray: 2 3;
      }
      .wire.emphasised {
        stroke: var(--vscode-focusBorder);
        stroke-width: 3px;
      }
      .card {
        position: absolute;
        box-sizing: border-box;
        background: var(--vscode-editorWidget-background, var(--vscode-editor-background));
        /* The theme's widget border was one or two levels off the background in light and dark, so
           a card lost its edge. A tint of the foreground keeps it visible; high contrast keeps its own. */
        border: 1px solid
          var(
            --vscode-contrastBorder,
            color-mix(in srgb, var(--vscode-foreground) 32%, transparent)
          );
        border-radius: 4px;
        padding: 6px 10px;
        overflow: hidden;
        display: flex;
        flex-direction: column;
        justify-content: space-between;
        cursor: pointer;
        outline: none;
      }
      .card:hover {
        border-color: var(--vscode-focusBorder);
      }
      .card.selected {
        border-color: var(--vscode-focusBorder);
        box-shadow: 0 0 0 1px var(--vscode-focusBorder);
      }
      .card:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: 1px;
      }
      .card-header {
        display: flex;
        align-items: center;
        gap: 6px;
        min-width: 0;
      }
      .type-icon {
        display: inline-flex;
        flex-shrink: 0;
        color: var(--accent, var(--escurel-muted));
      }
      .type-qualifier {
        min-width: 0;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        font-weight: 600;
        color: var(--vscode-foreground);
      }
      .low-zoom .card .type-qualifier {
        display: none;
      }
      .type-label {
        font-size: 0.8em;
        font-weight: 600;
        text-transform: uppercase;
        letter-spacing: 0.06em;
        color: var(--accent, var(--escurel-muted));
      }
      .type-line {
        display: flex;
        gap: 6px;
        align-items: baseline;
        min-width: 0;
      }
      .type-line .card-subtitle {
        flex: 1;
        min-width: 0;
      }
      /* Each type has its own accent colour, drawn as a bar on the card's left edge. The icon and
         the type word say the same thing, so colour is never the only cue. */
      .type-event {
        --accent: var(--escurel-event);
      }
      .type-cascade {
        --accent: var(--vscode-charts-yellow, var(--escurel-event));
      }
      .type-run {
        --accent: var(--escurel-run);
      }
      .type-changeset {
        --accent: var(--escurel-skill);
      }
      .type-page {
        --accent: var(--escurel-instance);
      }
      .card {
        border-left: 4px solid var(--accent, var(--escurel-border));
      }
      .card.compact {
        padding: 4px 10px;
        justify-content: center;
        gap: 3px;
        background: transparent;
      }
      .card.compact .card-title {
        font-weight: 500;
      }
      .compact-line {
        display: flex;
        align-items: center;
        gap: 6px;
        min-width: 0;
      }
      /* Work that waits on a person: a strong accent in the warning colour, a halo (static, no
         animation) and a badge. The badge and the reason are words, so it is not colour alone. */
      .card.needs-you {
        --accent: var(--vscode-editorWarning-foreground, var(--escurel-event));
        border: 2px solid var(--accent);
        border-left-width: 6px;
        background: color-mix(
          in srgb,
          var(--accent) 8%,
          var(--vscode-editorWidget-background, var(--vscode-editor-background))
        );
        box-shadow:
          0 0 0 3px color-mix(in srgb, var(--accent) 24%, transparent),
          0 2px 8px var(--vscode-widget-shadow, transparent);
      }
      .card.needs-you.selected {
        /* Selection is a ring BEYOND the halo: the warning border and halo stay. */
        border-color: var(--accent);
        box-shadow:
          0 0 0 3px color-mix(in srgb, var(--accent) 24%, transparent),
          0 0 0 5px var(--vscode-focusBorder);
      }
      .needs-row {
        display: flex;
        align-items: center;
        gap: 8px;
        min-width: 0;
      }
      .needs-badge {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        flex-shrink: 0;
        padding: 1px 8px 1px 6px;
        border-radius: 10px;
        border: 1px solid var(--accent);
        background: color-mix(in srgb, var(--accent) 30%, transparent);
        color: var(--vscode-foreground);
        font-size: 0.85em;
        font-weight: 700;
      }
      .needs-reason {
        font-size: 0.85em;
        color: var(--vscode-foreground);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .changeset-author {
        font-size: 0.85em;
        color: var(--escurel-muted);
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
      }
      .draft-list {
        display: flex;
        flex-direction: column;
        gap: 2px;
        margin: 2px 0;
      }
      .draft-entry {
        all: unset;
        box-sizing: border-box;
        display: block;
        height: 20px;
        line-height: 20px;
        padding: 0 4px;
        font-size: 0.85em;
        color: var(--vscode-textLink-foreground);
        cursor: pointer;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
      }
      .draft-entry:hover {
        text-decoration: underline;
      }
      .draft-entry:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
      }
      .draft-more {
        all: unset;
        box-sizing: border-box;
        display: block;
        height: 20px;
        line-height: 20px;
        padding: 0 4px;
        font-size: 0.85em;
        color: var(--vscode-textLink-foreground);
        cursor: pointer;
      }
      .draft-more:hover {
        text-decoration: underline;
      }
      .draft-more:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
      }
      .review-btn {
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground, var(--vscode-foreground));
        border: 1px solid var(--vscode-button-border, var(--escurel-border));
        font-size: 0.85em;
        padding: 1px 6px;
        border-radius: 2px;
      }
      .gate-actions button[aria-disabled='true'] {
        opacity: 0.55;
        cursor: not-allowed;
      }
      .gate-reason {
        flex-basis: 100%;
        font-size: 0.85em;
        color: var(--escurel-muted);
      }
      .gate-actions {
        flex-wrap: wrap;
      }
      .lane-divider {
        position: absolute;
        left: 0;
        height: 0;
        border-top: 1px dashed
          var(
            --vscode-contrastBorder,
            color-mix(in srgb, var(--vscode-foreground) 40%, var(--vscode-editor-background))
          );
        pointer-events: none;
      }
      .lane-caption {
        position: absolute;
        font-size: 0.85em;
        color: var(--escurel-muted);
        white-space: nowrap;
        pointer-events: none;
      }
      .card-title {
        font-weight: 600;
        font-size: 0.9em;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        flex: 1;
      }
      .card-subtitle {
        font-size: 0.85em;
        color: var(--escurel-muted);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .collapse-toggle {
        font-size: 0.85em;
        padding: 0 4px;
        line-height: 1.2;
        border: 1px solid var(--escurel-border);
        border-radius: 2px;
        color: var(--escurel-muted);
        background: transparent;
      }
      .collapse-toggle:hover {
        color: var(--vscode-foreground);
        border-color: var(--vscode-focusBorder);
      }
      .meta-line:first-child {
        color: var(--vscode-foreground);
      }
      .meta-lines {
        display: flex;
        flex-direction: column;
        gap: 2px;
        margin: 2px 0;
      }
      .meta-line {
        /* 11px at the editor's 13px: the cards were unreadable at 9.75px in dim grey. */
        font-size: 0.85em;
        color: var(--escurel-muted);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .card-footer {
        display: flex;
        align-items: center;
        gap: 6px;
        flex-wrap: wrap;
        margin-top: 2px;
      }
      .gate-actions {
        display: inline-flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }
      .gate-actions button {
        min-height: 24px;
        box-sizing: border-box;
        cursor: pointer;
      }
      .promote-btn {
        /* charts.green is a LIGHT green in dark and high-contrast themes; white on it was 1.8:1. */
        background: color-mix(in srgb, var(--escurel-run) 55%, black);
        color: var(--vscode-button-foreground);
        border: 1px solid transparent;
        font-size: 0.85em;
        padding: 3px 10px;
        border-radius: 2px;
      }
      .approve-btn {
        background: var(--vscode-button-background);
        color: var(--vscode-button-foreground);
        border: 1px solid var(--vscode-button-border, transparent);
        font-size: 0.85em;
        padding: 3px 10px;
        border-radius: 2px;
      }
      .retry-btn {
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground);
        border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
        font-size: 0.85em;
        padding: 3px 10px;
        border-radius: 2px;
      }
      .discard-btn {
        /* Quiet on purpose: available, never competing with Promote. No fill, no border (the
           wording and the red text are the cue), underlined on hover and focus. */
        background: transparent;
        color: var(--vscode-errorForeground);
        border: 1px solid transparent;
        font-size: 0.85em;
        padding: 3px 8px;
        border-radius: 2px;
      }
      .discard-btn:hover,
      .discard-btn:focus-visible {
        text-decoration: underline;
      }
      .status-message {
        display: flex;
        flex-direction: column;
        align-items: center;
        justify-content: center;
        gap: 12px;
        padding: 48px 16px;
        color: var(--escurel-muted);
        font-size: 1.1em;
      }
      .status-message.error {
        color: var(--vscode-errorForeground);
      }
      .reconnect {
        background: var(--vscode-button-background);
        color: var(--vscode-button-foreground);
        border: 1px solid transparent;
        padding: 4px 12px;
      }
      .reconnect:hover {
        background: var(--vscode-button-hoverBackground);
      }
    `]}willUpdate(e){if(e.has("view")&&this.view?.rootEventId!==this.lastRootEventId&&(this.lastRootEventId=this.view?.rootEventId,this.firstViewApplied=!1),this.selectedNodeId&&(e.has("view")||e.has("layout"))&&!this.view?.nodes.some(t=>t.id===this.selectedNodeId)&&(this.selectedNodeId=""),e.has("focus")||e.has("layout")){let t=this.layout?.nodes.filter(s=>!s.hidden)??[];t.some(s=>s.id===this.focusedNodeId)||(this.focusedNodeId=this.focus?.first&&t.some(s=>s.id===this.focus?.first)?this.focus.first:t[0]?.id??"")}}updated(){let e=this.shadowRoot?.querySelector(".canvas-area")??void 0;if(this.observeArea(e),this.firstViewApplied||!this.layout||!this.view||!e||!e.clientWidth)return;this.firstViewApplied=!0;let t=Gs(this.layout,Us(this.view,this.layout),{width:e.clientWidth,height:e.clientHeight});queueMicrotask(()=>{this.viewport=t})}observeArea(e){if(e===this.observedArea||(this.resizeObserver?.disconnect(),this.observedArea=e,!e))return;let t=()=>{let i=this.observedArea;i&&(i.clientWidth!==this.areaSize.width||i.clientHeight!==this.areaSize.height)&&(this.areaSize={width:i.clientWidth,height:i.clientHeight})};queueMicrotask(t),typeof ResizeObserver<"u"&&(this.resizeObserver=new ResizeObserver(t),this.resizeObserver.observe(e))}disconnectedCallback(){this.resizeObserver?.disconnect(),this.resizeObserver=void 0,this.observedArea=void 0,super.disconnectedCallback()}selectNode(e){this.selectedNodeId=e,this.focusedNodeId=e,this.panToFocusedNode()}focusNode(e){this.focusedNodeId=e,this.panToFocusedNode(),this.updateComplete.then(()=>{this.shadowRoot?.querySelector(`.card[data-node-id="${e}"]`)?.focus()})}panToFocusedNode(){let e=this.layout?.nodes.find(i=>i.id===this.focusedNodeId),t=this.shadowRoot?.querySelector(".canvas-area");if(e&&t){let i={width:t.clientWidth||800,height:t.clientHeight||600};this.viewport=Ns(this.viewport,e,i,20)}}renderChip(e){let t=zt(e.text),i=t.icon==="check"?Oe():t.icon==="cross"?kr():t.icon==="sync"?ut():t.icon==="clock"?wr():c;return o`<span class="chip ${e.tone} state-${Ws(e.text)}" title=${e.text}
      >${i}${t.text}</span
    >`}fit(){if(!this.layout)return;let e=this.shadowRoot?.querySelector(".canvas-area"),t={width:e?.clientWidth||800,height:e?.clientHeight||600},i=Os(this.layout.bounds,t,20,1);this.viewport={...i,y:Math.min(i.y,al)}}zoomBy(e){let t=this.shadowRoot?.querySelector(".canvas-area"),i={x:(t?.clientWidth||800)/2,y:(t?.clientHeight||600)/2};this.viewport=yn(this.viewport,i,this.viewport.zoom*e)}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}handlePointerDown(e){let t=e.target;t.closest(".card")||t.closest(".toolbar")||t.closest("button")||(this.isPanning=!0,this.panStart={x:e.clientX,y:e.clientY},this.viewportStart={x:this.viewport.x,y:this.viewport.y},e.currentTarget.setPointerCapture(e.pointerId))}handlePointerMove(e){if(!this.isPanning)return;let t=e.clientX-this.panStart.x,i=e.clientY-this.panStart.y;this.viewport={...this.viewport,x:this.viewportStart.x+t,y:this.viewportStart.y+i}}handlePointerUp(e){if(this.isPanning){this.isPanning=!1;try{e.currentTarget.releasePointerCapture(e.pointerId)}catch{}}}handleWheel(e){e.preventDefault();let t=e.currentTarget.getBoundingClientRect(),i={x:e.clientX-t.left,y:e.clientY-t.top},s=e.deltaY<0?1.1:.9;this.viewport=yn(this.viewport,i,this.viewport.zoom*s)}handleCardKeydown(e,t){if(e.target===e.currentTarget)switch(e.key){case"ArrowRight":{let i=this.focus?.steps[t]?.next;i&&(e.preventDefault(),this.focusNode(i));break}case"ArrowLeft":{let i=this.focus?.steps[t]?.back;i&&(e.preventDefault(),this.focusNode(i));break}case"ArrowUp":{let i=this.focus?.steps[t]?.up;i&&(e.preventDefault(),this.focusNode(i));break}case"ArrowDown":{let i=this.focus?.steps[t]?.down;i&&(e.preventDefault(),this.focusNode(i));break}case"Enter":{e.preventDefault(),this.send({type:"open-node",nodeId:t});break}case" ":{e.preventDefault(),this.selectNode(t),this.send({type:"select-node",nodeId:t});break}case"Escape":{e.preventDefault(),this.shadowRoot?.querySelector(".toolbar button")?.focus();break}case"+":case"=":{e.preventDefault(),this.zoomBy(1.25);break}case"-":case"_":{e.preventDefault(),this.zoomBy(.8);break}case"0":{e.preventDefault(),this.fit();break}}}treeLevel(e){let t=new Map(this.view?.nodes.map(a=>[a.id,a.parent])),i=1,s=new Set;for(let a=t.get(e);a&&!s.has(a);a=t.get(a))s.add(a),i+=1;return i}renderChangesetDetails(e){let t=e.changeset;if(!t||e.emphasis!=="needs-you")return c;let i=hr(t.at,this.clock()),s=[t.author,i].filter(Boolean).join(" \xB7 "),a=t.drafts.slice(0,4),d=t.drafts.length-a.length;return o`
      ${s?o`<div class="changeset-author" title="${t.at??""}">${s}</div>`:c}
      <div class="draft-list">
        ${a.map(l=>o`<button
              class="draft-entry"
              title="Open ${l.title}"
              @click=${p=>{p.stopPropagation(),this.send({type:"open-node",nodeId:l.id})}}
            >
              ${l.title}
            </button>`)}
        ${d>0?o`<button
                class="draft-more"
                title="Open the whole changeset"
                @click=${l=>{l.stopPropagation(),this.send({type:"open-node",nodeId:e.id})}}
              >
                +${d} more
              </button>`:c}
      </div>
    `}renderScrollbars(){if(!this.layout)return c;let e=Ks(this.viewport,this.layout.bounds,this.areaSize),t=(s,a)=>{let d=s==="h"?{left:`${a.pos*100}%`,width:`${a.size*100}%`}:{top:`${a.pos*100}%`,height:`${a.size*100}%`};return o`<div
        class="scroll-track ${s}"
        aria-hidden="true"
        @pointerdown=${l=>l.stopPropagation()}
      >
        <div
          class="scroll-thumb ${s}"
          ${me(d)}
          @pointerdown=${l=>this.startThumbDrag(l,s)}
          @pointermove=${l=>this.moveThumbDrag(l)}
          @pointerup=${()=>this.thumbDrag=void 0}
          @pointercancel=${()=>this.thumbDrag=void 0}
        ></div>
      </div>`},i=Qs(this.layout,this.viewport,this.areaSize.width);return o`${e.h?t("h",e.h):c}${e.v?t("v",e.v):c}${i>0?o`<div class="edge-fade" aria-hidden="true"></div>
            <button
              class="edge-more"
              title="Show the rest of the thread"
              @pointerdown=${s=>s.stopPropagation()}
              @click=${()=>this.panRight()}
            >
              ${i} more ${i===1?"stage":"stages"} →
            </button>`:c}`}panRight(){if(!this.layout)return;let e=this.areaSize.width||800,t=e-this.layout.bounds.width*this.viewport.zoom;this.viewport={...this.viewport,x:Math.max(t,this.viewport.x-Math.round(e*.8))}}startThumbDrag(e,t){e.stopPropagation(),this.thumbDrag={axis:t,start:t==="h"?e.clientX:e.clientY,origin:t==="h"?this.viewport.x:this.viewport.y},e.currentTarget.setPointerCapture(e.pointerId)}moveThumbDrag(e){let t=this.thumbDrag;if(!t||!this.layout)return;let i=t.axis==="h"?this.areaSize.width:this.areaSize.height,s=(t.axis==="h"?this.layout.bounds.width:this.layout.bounds.height)*this.viewport.zoom;if(i<=0)return;let a=((t.axis==="h"?e.clientX:e.clientY)-t.start)*(s/i),d=Math.min(0,i-s),l=Math.max(d,Math.min(0,t.origin-a));this.viewport=t.axis==="h"?{...this.viewport,x:l}:{...this.viewport,y:l}}renderCard(e,t,i){let s=e.id===this.focusedNodeId,a=e.id===this.selectedNodeId,d=Hs(e,this.view?.rootEventId??""),l=e.emphasis==="compact",p=e.needsYou,h=[`${d.label}: ${e.title}${d.qualifier?` (${d.qualifier})`:""}`,e.subtitle,e.state,p?`needs you: ${p.text}`:void 0].filter(Boolean).join(", "),u=l||i?[`${d.label}: ${e.title}${d.qualifier?` (${d.qualifier})`:""}`,e.subtitle,e.state,p?.text,...e.meta].filter(Boolean).join(`
`):c,v=e.subtitle&&e.subtitle!==d.label?e.subtitle:void 0,f=e.children.some(x=>this.layout?.nodes.find(w=>w.id===x)?.hidden===!0);return o`
      <div
        class="card type-${d.type} ${l?"compact":""} ${p?"needs-you":""} ${a?"selected":""}"
        data-node-id="${e.id}"
        role="treeitem"
        aria-level="${this.treeLevel(e.id)}"
        aria-selected="${a?"true":"false"}"
        aria-label="${h}"
        title=${u}
        aria-expanded="${e.collapsible?f?"false":"true":c}"
        tabindex="${s?"0":"-1"}"
        ${me({left:`${t.x}px`,top:`${t.y}px`,width:`${t.width}px`,height:`${t.height}px`})}
        @click=${()=>{this.selectNode(e.id),this.send({type:"select-node",nodeId:e.id})}}
        @dblclick=${()=>this.send({type:"open-node",nodeId:e.id})}
        @pointerenter=${()=>this.hoveredNodeId=e.id}
        @pointerleave=${()=>{this.hoveredNodeId===e.id&&(this.hoveredNodeId="")}}
        @keydown=${x=>this.handleCardKeydown(x,e.id)}
      >
        <div class="card-header">
          <span class="type-icon">${Ls(d.type)}</span>
          <span class="card-title" title="${e.title}">${e.title}</span>
          ${e.collapsible?o`<button
                  class="collapse-toggle"
                  aria-label="Toggle collapse ${e.title}"
                  @click=${x=>{x.stopPropagation(),this.send({type:"toggle-collapse",nodeId:e.id})}}
                >
                  ${f?"\u25B6":"\u25BC"}
                </button>`:c}
        </div>
        ${l?o`<div class="compact-line">
                <span class="type-label">${d.label}</span>
                ${d.qualifier?o`<span class="type-qualifier" title=${d.qualifier}
                        >${d.qualifier}</span
                      >`:c}
                ${e.chips.map(x=>this.renderChip(x))}
              </div>`:o`<div class="type-line">
                  <span class="type-label">${d.label}</span>
                  ${d.qualifier?o`<span class="type-qualifier" title=${d.qualifier}
                          >${d.qualifier}</span
                        >`:c}
                  ${v?o`<span class="card-subtitle" title="${v}">${v}</span>`:c}
                </div>
                ${p?o`<div class="needs-row">
                        <span class="needs-badge"
                          >${Bs()}<span class="needs-text">Needs you</span></span
                        >
                        <span class="needs-reason" title="${p.text}">${p.text}</span>
                      </div>`:c}
                ${this.renderChangesetDetails(e)}
                ${e.meta.length&&!e.changeset?.drafts.length?o`<div class="meta-lines">
                        ${e.meta.slice(0,4).map(x=>o`<div class="meta-line">${x}</div>`)}
                      </div>`:c}`}
        ${l?c:o`<div class="card-footer">
                ${e.chips.map(x=>this.renderChip(x))}
                ${p?.reason==="approve-plan"?o`<div class="gate-actions">
                        <button
                          class="approve-btn"
                          @click=${x=>{x.stopPropagation(),this.send({type:"run-control",action:"approve",runId:e.id})}}
                        >
                          Approve plan
                        </button>
                      </div>`:p?.reason==="failed"?o`<div class="gate-actions">
                          <button
                            class="retry-btn"
                            @click=${x=>{x.stopPropagation(),this.send({type:"run-control",action:"retry",runId:e.id})}}
                          >
                            Retry
                          </button>
                        </div>`:c}
                ${e.gate?o`<div class="gate-actions">
                        <button
                          class="promote-btn"
                          aria-disabled=${e.gate.disabledReason?"true":c}
                          @click=${x=>{x.stopPropagation(),!e.gate?.disabledReason&&this.send({type:"promote",changesetId:e.gate?.changesetId,draftId:e.gate?.draftId})}}
                        >
                          ${e.kind==="changeset"?`Promote all ${e.gate.drafts}`:"Promote"}
                        </button>
                        <button
                          class="discard-btn"
                          aria-disabled=${e.gate.disabledReason?"true":c}
                          @click=${x=>{x.stopPropagation(),!e.gate?.disabledReason&&this.send({type:"discard",changesetId:e.gate?.changesetId,draftId:e.gate?.draftId})}}
                        >
                          Discard
                        </button>
                        ${e.kind==="changeset"?o`<button
                                class="review-btn"
                                @click=${x=>{x.stopPropagation(),this.send({type:"open-node",nodeId:e.id})}}
                              >
                                Review changes
                              </button>`:c}
                        ${e.gate.disabledReason?o`<span class="gate-reason">${e.gate.disabledReason}</span>`:c}
                      </div>`:c}
              </div>`}
      </div>
    `}render(){if(this.error)return o`
        <div class="status-message error" role="alert">
          <span>${this.error.message}</span>
          ${this.error.canReconnect?o`<button class="reconnect" @click=${()=>this.send({type:"refresh"})}>
                  Reconnect
                </button>`:o`<span class="muted">Close this panel and open the thread again.</span>`}
        </div>
      `;if(!this.view||!this.layout||!this.focus)return o`<div class="status-message" role="status">Loading thread…</div>`;if(this.view.nodes.length===0)return o`<div class="status-message empty" role="status">No events in this thread.</div>`;let e=js(this.viewport.zoom),t=new Map(this.view.nodes.map(s=>[s.id,s])),i=this.layout.nodes.filter(s=>!s.hidden);return o`
      <div class="toolbar" role="group" aria-label="Thread canvas controls">
        <button aria-label="Zoom out" @click=${()=>this.zoomBy(.8)}>−</button>
        <span class="zoom-level" aria-live="polite">${Math.round(this.viewport.zoom*100)}%</span>
        ${e?o`<span class="zoom-hint" title="Zoomed out: cards show icon, type, title and state, without their details. Zoom in to 85% for the details.">overview</span>`:c}
        <button aria-label="Zoom in" @click=${()=>this.zoomBy(1.25)}>+</button>
        <button aria-label="Fit graph to view" data-action="fit" @click=${()=>this.fit()}>
          Fit
        </button>
        <button
          aria-label="Expand all"
          data-action="expand-all"
          @click=${()=>this.send({type:"expand-all"})}
        >
          Expand all
        </button>
      </div>

      <div class="main-split">
        <div
          class="canvas-area ${this.isPanning?"panning":""} ${e?"low-zoom":""}"
          ${me({"--zoom":String(this.viewport.zoom)})}
          role="tree"
          aria-label="Thread execution tree"
          @pointerdown=${this.handlePointerDown}
          @pointermove=${this.handlePointerMove}
          @pointerup=${this.handlePointerUp}
          @pointercancel=${this.handlePointerUp}
          @wheel=${this.handleWheel}
        >
          <div class="header-pinned-strip">
            <div
              class="header-transformed-track"
              ${me({transform:`translateX(${this.viewport.x}px)`})}
            >
              ${this.layout.columnHeaders.map(s=>o`<div
                    class="column-header"
                    role="heading"
                    aria-level="2"
                    aria-label=${s.label}
                    ${me({left:`${s.x*this.viewport.zoom}px`})}
                  >
                    ${e?s.label.split("\xB7")[0].trim():s.label}
                  </div>`)}
            </div>
          </div>

          <div
            class="transformed-viewport"
            ${me({transform:`translate(${this.viewport.x}px, ${this.viewport.y}px) scale(${this.viewport.zoom})`})}
          >
            <svg
              class="wires-layer"
              width="${this.layout.bounds.width}"
              height="${this.layout.bounds.height}"
            >
              <defs>
                <!-- The arrowhead at the end of a connector: what the line leads to. -->
                <marker
                  id="wire-head"
                  viewBox="0 0 10 10"
                  refX="9"
                  refY="5"
                  markerWidth="6"
                  markerHeight="6"
                  orient="auto"
                >
                  <path class="wire-head" d="M0 1 L10 5 L0 9 z" />
                </marker>
                <marker
                  id="wire-head-emphasised"
                  viewBox="0 0 10 10"
                  refX="9"
                  refY="5"
                  markerWidth="5"
                  markerHeight="5"
                  orient="auto"
                >
                  <path class="wire-head emphasised" d="M0 1 L10 5 L0 9 z" />
                </marker>
              </defs>
              ${this.layout.wires.map(s=>{let a=s.from===this.selectedNodeId||s.to===this.selectedNodeId||s.from===this.hoveredNodeId||s.to===this.hoveredNodeId;return Y`<path
                  d="${s.path}"
                  class="wire ${s.style} ${a?"emphasised":""}"
                  marker-end="url(#${a?"wire-head-emphasised":"wire-head"})"
                />`})}
            </svg>

            ${this.layout.lanes.filter(s=>s.index>0).map(s=>o`
                  <div
                    class="lane-divider"
                    aria-hidden="true"
                    ${me({top:`${s.y-6}px`,width:`${this.layout.bounds.width}px`})}
                  ></div>
                  <div
                    class="lane-caption"
                    aria-hidden="true"
                    ${me({top:`${s.y-24}px`,left:`${32}px`})}
                  >
                    follow-up${s.title?o` · ${s.title}`:c}
                  </div>
                `)}
            ${i.map(s=>{let a=t.get(s.id);return a?this.renderCard(a,s,e):c})}
          </div>
          ${this.renderScrollbars()}
        </div>
      </div>
    `}};g([k({attribute:!1})],le.prototype,"view",2),g([k({attribute:!1})],le.prototype,"layout",2),g([k({attribute:!1})],le.prototype,"focus",2),g([k({attribute:!1})],le.prototype,"error",2),g([k({attribute:!1})],le.prototype,"clock",2),g([m()],le.prototype,"focusedNodeId",2),g([m()],le.prototype,"selectedNodeId",2),g([m()],le.prototype,"hoveredNodeId",2),g([m()],le.prototype,"viewport",2),g([m()],le.prototype,"isPanning",2),g([m()],le.prototype,"areaSize",2);customElements.get("escurel-thread-canvas")||customElements.define("escurel-thread-canvas",le);var $n=class extends P{constructor(){super(...arguments);this.onWikilink=e=>{e.stopPropagation(),this.emit({type:"open-wikilink",wikilink:e.detail})}}static{this.properties={state:{attribute:!1}}}static{this.styles=[B,ie,M`
      :host {
        display: flex;
        flex-direction: column;
        height: 100vh;
        box-sizing: border-box;
        background: var(--vscode-sideBar-background, var(--vscode-editor-background));
      }
      header {
        display: flex;
        gap: 6px;
        align-items: center;
        padding: 6px 8px;
        border-bottom: 1px solid var(--escurel-border);
      }
      header .title {
        flex: 1;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        font-weight: 600;
      }
      details.recent {
        padding: 2px 8px 6px;
        border-bottom: 1px solid var(--escurel-border);
      }
      details.recent ul {
        list-style: none;
        margin: 4px 0 0;
        padding: 0;
        max-height: 30vh;
        overflow: auto;
      }
      details.recent button {
        width: 100%;
        text-align: left;
        border-color: transparent;
      }
      .log {
        flex: 1;
        overflow: auto;
        padding: 8px;
        display: flex;
        flex-direction: column;
        gap: 10px;
      }
      .msg .who {
        font-size: 0.9em;
        color: var(--escurel-muted);
        margin-bottom: 2px;
      }
      .msg.user .text {
        white-space: pre-wrap;
        padding: 4px 8px;
        border-left: 2px solid var(--escurel-instance);
      }
      .msg.assistant .text {
        padding: 0 8px;
        border-left: 2px solid var(--escurel-run);
      }
      .msg.assistant.failed .text,
      .msg.assistant.cancelled .text {
        border-left-color: var(--escurel-run-failed);
      }
      .state-word {
        font-weight: 600;
      }
      .pending,
      .notice,
      .empty {
        color: var(--escurel-muted);
        font-style: italic;
      }
      .row-actions {
        margin-top: 4px;
      }
      .row-actions button {
        color: var(--vscode-textLink-foreground);
        border-color: transparent;
        padding: 0 4px;
      }
      .focus {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
        padding: 6px 8px 0;
        border-top: 1px solid var(--escurel-border);
      }
      .focus .chip {
        display: inline-flex;
        align-items: center;
        gap: 2px;
        padding: 0 0 0 6px;
        border: 1px solid var(--escurel-instance);
        border-radius: 10px;
        font-size: 0.9em;
      }
      .focus .chip button {
        border-color: transparent;
        padding: 0 6px;
      }
      form {
        display: flex;
        gap: 6px;
        padding: 6px 8px 8px;
        border-top: 1px solid var(--escurel-border);
      }
      textarea {
        flex: 1;
        resize: vertical;
        min-height: 2.6em;
        font: inherit;
        color: var(--vscode-input-foreground);
        background: var(--vscode-input-background);
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        padding: 4px;
      }
      textarea:focus-visible {
        outline: 1px solid var(--vscode-focusBorder);
      }
      .send {
        align-self: flex-end;
        color: var(--vscode-button-foreground);
        background: var(--vscode-button-background);
      }
      .status {
        padding: 12px 8px;
        color: var(--escurel-muted);
      }
    `]}emit(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}connectedCallback(){super.connectedCallback(),this.addEventListener("escurel-wikilink",this.onWikilink)}disconnectedCallback(){this.removeEventListener("escurel-wikilink",this.onWikilink),super.disconnectedCallback()}send(e){let t=e.querySelector("textarea"),i=t.value.trim();!i||!this.state?.canSend||(this.emit({type:"send",text:i}),t.value="")}onKeydown(e){e.key!=="Enter"||e.shiftKey||e.isComposing||(e.preventDefault(),this.send(e.currentTarget.form))}row(e){switch(e.kind){case"user":return o`<div class="msg user" role="article" aria-label="Your question">
          <div class="who">You</div>
          <div class="text">${e.text}</div>
        </div>`;case"assistant":{let t=e.status==="failed"?"Failed":e.status==="cancelled"?"Stopped":"";return o`<div
          class="msg assistant ${e.status}"
          role="article"
          aria-label=${t?`Answer (${t.toLowerCase()})`:"Answer"}
        >
          <div class="who">
            Escurel${t?o` · <span class="state-word">${t}</span>`:c}
          </div>
          <div class="text md">${G(e.text)}</div>
          ${e.runId||e.drafts.length?this.rowActions(e):c}
        </div>`}case"pending":return o`<div class="pending" role="status" aria-busy="true">${e.text}</div>`;case"notice":return o`<div class="notice" role="status">${e.text}</div>`}}rowActions(e){return o`<div class="row-actions">
      ${e.drafts.map((t,i)=>o`<button
            type="button"
            class="review"
            title="Open the proposed change to approve or discard it"
            @click=${()=>this.emit({type:"review-draft",key:e.key,index:i})}
          >
            Review change ${i+1}
          </button>`)}
      ${e.runId?o`<button
              type="button"
              class="show-run"
              @click=${()=>this.emit({type:"show-run",key:e.key})}
            >
              Show how I got this
            </button>`:c}
    </div>`}render(){let e=this.state;return e?e.status!=="ready"?o`<div class="status" role="status">${e.message??""}</div>`:o`
      <header>
        <span class="title">${e.current?.title??"New chat"}</span>
        <button type="button" class="new" @click=${()=>this.emit({type:"new-chat"})}>
          New chat
        </button>
      </header>
      ${e.recent.length?o`<details class="recent">
              <summary>Recent</summary>
              <ul>
                ${e.recent.map(t=>o`<li>
                      <button
                        type="button"
                        aria-current=${e.current?.key===t.key?"true":"false"}
                        @click=${()=>this.emit({type:"open-conversation",key:t.key})}
                      >
                        ${t.title}
                      </button>
                    </li>`)}
              </ul>
            </details>`:c}
      <div class="log" role="log" aria-live="polite" aria-label="Conversation">
        ${e.rows.length?e.rows.map(t=>this.row(t)):o`<p class="empty">Ask a question about what this knowledge base knows.</p>`}
      </div>
      ${e.focus.length?o`<div class="focus" role="group" aria-label="Focus for the next question">
              ${e.focus.map(t=>o`<span class="chip"
                    >${t.title}
                    <button
                      type="button"
                      aria-label=${`Remove ${t.title} from the focus`}
                      @click=${()=>this.emit({type:"remove-focus",key:t.key})}
                    >
                      ×
                    </button></span
                  >`)}
            </div>`:c}
      <form
        @submit=${t=>{t.preventDefault(),this.send(t.currentTarget)}}
      >
        <textarea
          aria-label="Ask a question"
          placeholder="Ask a question"
          title="Enter sends, Shift+Enter starts a new line"
          @keydown=${t=>this.onKeydown(t)}
        ></textarea>
        <button type="submit" class="send" ?disabled=${!e.canSend}>Send</button>
      </form>
    `:o`<div class="status" role="status">Loading…</div>`}};customElements.define("escurel-chat",$n);var _n=50;function dl(n){let r=/^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/.exec(n);if(!r)return{entries:[],body:n};let e=r[1]??"",t=r[2]??"",i=[];for(let s of e.split(/\r?\n/)){let a=s.trim();if(!a||a.startsWith("#"))continue;let d=a.indexOf(":");d<=0||i.push({key:a.slice(0,d).trim(),value:a.slice(d+1).trim().replace(/^["']|["']$/g,"")})}return{entries:i,body:t}}function ll(n){let r=new Set,e=[],t=i=>{for(let s of i)if(s.t==="wikilink")r.add(`[[${s.target}]]`);else if(s.t==="link"){let a=s.c.map(d=>"v"in d?d.v:"").join("");mr(a,s.href)&&e.push(`Link label "${a}" differs from destination host ${Ft(s.href)}`)}else"c"in s&&Array.isArray(s.c)&&t(s.c)};for(let i of br(n))if("c"in i&&Array.isArray(i.c))if(i.t==="quote")for(let s of i.c)"c"in s&&Array.isArray(s.c)&&t(s.c);else t(i.c);else if(i.t==="ul"||i.t==="ol")for(let s of i.items)t(s);else i.t==="table"&&(i.head.forEach(t),i.rows.forEach(s=>s.forEach(t)));return{wikilinks:[...r],linkWarnings:e}}function cl(n){return Number.isFinite(n)?new Date(n).toISOString().replace(".000Z","Z"):"unknown"}function ul(){let n=Date.now();return{since:new Date(n-30*864e5).toISOString(),until:new Date(n).toISOString()}}var N=class extends P{constructor(){super(...arguments);this.activeTab="markdown";this.markdownSource="";this.initialQueryRef="";this.loading=!1;this.resolvedLinks={};this.tools=[];this.toolProfile="all";this.agents=[];this.runtimes=[];this.credentials=[];this.endpoints=[];this.endpointProbes=[];this.bindingProbes=[];this.packs=[];this.queryRef="";this.queryParamsText="{}";this.probingEndpoints=!1;this.probingBindings=!1;this.runningQuery=!1;this.webhookConfigured=!1;this.webhookDeliveries=[];this.loadedTabs=new Set}static{this.styles=[B,ie,M`
      :host {
        display: flex;
        flex-direction: column;
        box-sizing: border-box;
        width: 100%;
        max-width: 100%;
        min-width: 0;
        height: 100%;
        min-height: 0;
        overflow: hidden;
        container-type: inline-size;
        background: var(--vscode-editor-background);
        color: var(--vscode-foreground);
        font-family: var(--vscode-font-family);
        font-size: var(--vscode-font-size);
      }

      *,
      *::before,
      *::after {
        box-sizing: border-box;
      }

      header.shell-header {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px 16px;
        width: 100%;
        min-width: 0;
        padding: 10px 16px;
        background: var(--vscode-sideBar-background);
        border-bottom: 1px solid var(--escurel-border);
        flex-shrink: 0;
      }

      .brand {
        display: flex;
        align-items: center;
        gap: 8px;
        min-width: 0;
        font-weight: 600;
      }

      .meta {
        display: flex;
        align-items: center;
        gap: 6px;
        min-width: 0;
        max-width: 100%;
        flex-shrink: 0;
        color: var(--escurel-muted);
        font-size: 0.9em;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
      }

      .meta-subject {
        min-width: 0;
        overflow: hidden;
        text-overflow: ellipsis;
      }

      .meta-tenant {
        flex-shrink: 0;
      }

      nav.tabs {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
        width: 100%;
        min-width: 0;
        padding: 6px 16px;
        background: var(--vscode-sideBar-background);
        border-bottom: 1px solid var(--escurel-border);
        flex-shrink: 0;
      }

      button.tab {
        appearance: none;
        font: inherit;
        background: transparent;
        color: var(--vscode-foreground);
        border: 1px solid transparent;
        border-radius: 6px;
        padding: 5px 10px;
        cursor: pointer;
      }

      button.tab:hover {
        background: var(--vscode-list-hoverBackground);
      }

      button.tab[aria-selected='true'] {
        background: var(--vscode-editor-background);
        border-color: var(--vscode-focusBorder);
        color: var(--vscode-textLink-foreground);
        font-weight: 600;
      }

      button.action {
        font: inherit;
        background: var(--vscode-button-background);
        color: var(--vscode-button-foreground);
        border: 1px solid transparent;
        border-radius: 6px;
        padding: 5px 10px;
        cursor: pointer;
      }

      button.action:hover:not(:disabled) {
        background: var(--vscode-button-hoverBackground);
      }

      button.action.secondary {
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground);
        border-color: var(--escurel-border);
      }

      button.action.secondary:hover:not(:disabled) {
        background: var(--vscode-button-secondaryHoverBackground);
      }

      button:focus-visible,
      textarea:focus-visible,
      input:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: 1px;
      }

      main.shell-body {
        flex: 1;
        width: 100%;
        min-width: 0;
        min-height: 0;
        overflow: auto;
        padding: 14px 16px;
      }

      .tool-profile-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px 12px;
        margin-bottom: 12px;
      }

      .segmented {
        display: inline-flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 2px;
        padding: 3px;
        border-radius: 8px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background);
      }

      button.seg-btn {
        appearance: none;
        font: inherit;
        font-size: 0.88em;
        font-weight: 500;
        line-height: 1.2;
        padding: 5px 11px;
        border-radius: 6px;
        border: 1px solid transparent;
        background: transparent;
        color: var(--escurel-muted);
        cursor: pointer;
        white-space: nowrap;
      }

      button.seg-btn:hover {
        color: var(--vscode-foreground);
        background: var(--vscode-list-hoverBackground);
      }

      button.seg-btn[aria-pressed='true'] {
        background: color-mix(in srgb, var(--vscode-charts-blue) 14%, var(--vscode-editor-background));
        border-color: color-mix(in srgb, var(--vscode-charts-blue) 40%, var(--escurel-border));
        color: var(--vscode-textLink-foreground);
        font-weight: 600;
      }

      .tool-profile-hint {
        color: var(--escurel-muted);
        font-size: 0.85em;
      }

      .grid-two {
        display: grid;
        grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
        gap: 14px;
      }

      @container (max-width: 860px) {
        .grid-two {
          grid-template-columns: minmax(0, 1fr);
        }
      }

      .card {
        background: var(--vscode-editorWidget-background);
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        padding: 12px;
        margin-bottom: 12px;
      }

      .card h2,
      .card h3 {
        margin: 0 0 8px;
        font-size: 1em;
        font-weight: 600;
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }

      .badge {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        padding: 1px 6px;
        border-radius: 999px;
        font-size: 0.8em;
        background: var(--vscode-badge-background);
        color: var(--vscode-badge-foreground);
        border: 1px solid var(--escurel-border);
      }

      .badge.ok,
      .badge.warn,
      .badge.bad,
      .badge.accent,
      .badge.admin {
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }

      .badge.ok {
        color: var(--vscode-charts-green);
      }

      .badge.warn {
        color: var(--vscode-editorWarning-foreground);
      }

      .badge.bad {
        color: var(--vscode-errorForeground);
      }

      .badge.accent {
        color: var(--vscode-charts-blue);
      }

      .badge.admin {
        color: var(--vscode-charts-purple);
      }

      .badge-row {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
      }

      textarea.md-input,
      input.field,
      textarea.field {
        width: 100%;
        box-sizing: border-box;
        font-family: var(--vscode-editor-font-family);
        font-size: 0.92em;
        padding: 8px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border);
        background: var(--vscode-input-background);
        color: var(--vscode-input-foreground);
      }

      textarea.md-input {
        min-height: 240px;
        resize: vertical;
      }

      .table-wrap {
        overflow-x: auto;
      }

      table {
        width: 100%;
        border-collapse: collapse;
        font-size: 0.92em;
      }

      th,
      td {
        text-align: left;
        padding: 6px 8px;
        border-bottom: 1px solid var(--escurel-border);
        vertical-align: top;
      }

      th {
        color: var(--escurel-muted);
        font-weight: 600;
        background: var(--vscode-sideBar-background);
      }

      .mono {
        font-family: var(--vscode-editor-font-family);
      }

      .muted {
        color: var(--escurel-muted);
      }

      .error-box {
        padding: 8px 10px;
        border-radius: 6px;
        border: 1px solid var(--vscode-errorForeground);
        color: var(--vscode-errorForeground);
        margin-bottom: 10px;
      }

      .toolbar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        margin-bottom: 10px;
      }

      .query-form {
        display: grid;
        grid-template-columns: minmax(140px, 1fr) minmax(160px, 2fr) auto;
        gap: 8px;
        align-items: center;
        margin-bottom: 10px;
      }

      @container (max-width: 720px) {
        .query-form {
          grid-template-columns: minmax(0, 1fr);
        }
      }

      .preview-box {
        border: 1px solid var(--escurel-border);
        border-radius: 6px;
        padding: 10px;
        background: var(--vscode-editor-background);
      }

      .empty {
        padding: 16px;
        text-align: center;
        color: var(--escurel-muted);
      }

      .kv-list {
        display: grid;
        grid-template-columns: auto minmax(0, 1fr);
        gap: 4px 12px;
        margin: 0;
      }

      .kv-list dt {
        color: var(--escurel-muted);
        font-family: var(--vscode-editor-font-family);
      }

      .kv-list dd {
        margin: 0;
        word-break: break-word;
      }
    `]}willUpdate(e){e.has("defaultToolProfile")&&(this.toolProfile=this.defaultToolProfile??"all"),e.has("initialQueryRef")&&this.initialQueryRef&&this.queryRef!==this.initialQueryRef&&(this.queryRef=this.initialQueryRef),e.has("transport")&&this.transport&&(this.toolProfile=this.defaultToolProfile??"all")}updated(e){e.has("transport")&&this.transport?(this.loadedTabs.clear(),queueMicrotask(()=>void this.bootstrap())):e.has("activeTab")&&this.transport&&queueMicrotask(()=>void this.loadTab(this.activeTab))}async bootstrap(){if(this.transport){this.loading=!0,this.error=void 0;try{this.caps=await xi(this.transport),await this.loadTab(this.activeTab)}catch(e){this.error=e instanceof Error?e.message:String(e)}finally{this.loading=!1}}}async loadTab(e,t=!1){if(this.transport&&!(!t&&this.loadedTabs.has(e))){this.error=void 0;try{if(e==="tools")this.tools=this.transport.listToolDescriptors?await this.transport.listToolDescriptors():(await this.transport.listTools()).map(i=>({name:i})),this.loadedTabs.add(e);else if(e==="agents"&&this.caps?.hasAgents){if(this.agents=this.transport.listAgents?await this.transport.listAgents():[],this.caps.isAdmin&&this.transport.usageReport)try{this.agentUsage=await this.transport.usageReport({group_by:["agent"],...ul()}),this.agentUsageNotice=void 0}catch(i){this.agentUsage=void 0,this.agentUsageNotice=i instanceof Error?i.message:"Run metrics require admin access."}else this.agentUsage=void 0,this.agentUsageNotice="30d run and cost metrics require an admin sign-in.";this.loadedTabs.add(e)}else if(e==="runtimes"&&this.caps?.hasRuntimes){let i=this.transport.listRuntimes?await this.transport.listRuntimes():{runtimes:[]};this.runtimes=i.runtimes??[],this.loadedTabs.add(e)}else if(e==="backends"&&this.caps?.hasBackends){let[i,s,a]=await Promise.all([this.transport.listCredentials?.().catch(()=>({credentials:[]})),this.transport.listEndpoints?.().catch(()=>({endpoints:[]})),this.transport.listPacks?.().catch(()=>({packs:[]}))]);this.credentials=i?.credentials??[],this.endpoints=s?.endpoints??[],this.packs=a?.packs??[],this.loadedTabs.add(e)}else if(e==="webhooks"&&this.caps?.hasWebhooks){let i=await this.transport.listWebhookDeliveries?.(100);this.webhookConfigured=!!i?.configured,this.webhookDeliveries=i?.deliveries??[],this.loadedTabs.add(e)}}catch(i){this.error=i instanceof Error?i.message:String(i)}}}selectTab(e){this.activeTab=e}async validateWikilinks(e){if(!this.transport||!e.length)return;let t={...this.resolvedLinks};await Promise.all(e.map(async i=>{try{let s=await this.transport.resolve(i);t[i]=s.exists?"valid":"missing"}catch{t[i]="unchecked"}})),this.resolvedLinks=t}async runEndpointProbe(){if(this.transport?.validateEndpoints){this.probingEndpoints=!0;try{let e=await this.transport.validateEndpoints();this.endpointProbes=e.endpoints??[]}catch(e){this.error=e instanceof Error?e.message:String(e)}finally{this.probingEndpoints=!1}}}async runBindingProbe(){if(this.transport?.validateBindings){this.probingBindings=!0;try{let e=await this.transport.validateBindings();this.bindingProbes=e.bindings??[]}catch(e){this.error=e instanceof Error?e.message:String(e)}finally{this.probingBindings=!1}}}async runQueryInstance(){if(this.transport?.queryInstance){this.runningQuery=!0,this.queryError=void 0;try{let e=this.queryParamsText.trim()?JSON.parse(this.queryParamsText):{};if(!e||typeof e!="object"||Array.isArray(e))throw new Error("Parameters must be a JSON object.");let t={};for(let[i,s]of Object.entries(e))typeof s=="string"||typeof s=="number"||typeof s=="boolean"?t[i]=s:t[i]=JSON.stringify(s);this.queryResult=await this.transport.queryInstance({ref:this.queryRef.trim(),params:t})}catch(e){this.queryError=e instanceof Error?e.message:String(e)}finally{this.runningQuery=!1}}}visibleTabs(){let e=[{id:"markdown",label:"Markdown"},{id:"tools",label:"Tools"}];return this.caps?.hasAgents&&e.push({id:"agents",label:"Agents"}),this.caps?.hasRuntimes&&e.push({id:"runtimes",label:"Runtimes"}),this.caps?.hasBackends&&e.push({id:"backends",label:"Backends & Packs"}),this.caps?.hasWebhooks&&e.push({id:"webhooks",label:"Webhooks & Shadow"}),e}renderMarkdownTab(){let{entries:e,body:t}=dl(this.markdownSource),{wikilinks:i,linkWarnings:s}=ll(t);return o`
      <div class="grid-two">
        <div class="card">
          <h2>
            <span>Markdown Inspector</span>
            <button
              type="button"
              class="action secondary"
              data-action="validate-links"
              @click=${()=>void this.validateWikilinks(i)}
            >
              Validate wikilinks (${i.length})
            </button>
          </h2>
          <textarea
            class="md-input"
            aria-label="Markdown source"
            placeholder="Paste a page's Markdown here to check its frontmatter and wikilinks."
            .value=${this.markdownSource}
            @input=${a=>{this.markdownSource=a.target.value}}
          ></textarea>
        </div>
        <div>
          <div class="card">
            <h3>Frontmatter (${e.length})</h3>
            ${e.length?o`<dl class="kv-list">
                  ${e.map(a=>o`<dt>${a.key}</dt><dd>${a.value}</dd>`)}
                </dl>`:o`<div class="muted">No frontmatter block detected.</div>`}
          </div>
          <div class="card">
            <h3>Wikilinks (${i.length})</h3>
            ${i.length?o`<div class="badge-row">
                  ${i.map(a=>{let d=this.resolvedLinks[a]??"unchecked";return o`<span class="badge mono ${d==="valid"?"ok":d==="missing"?"bad":""}">${a} · ${d}</span>`})}
                </div>`:o`<div class="muted">No wikilinks found.</div>`}
            ${s.map(a=>o`<div class="error-box">${a}</div>`)}
          </div>
          <div class="card">
            <h3>Preview</h3>
            <div class="preview-box md">${G(t)}</div>
          </div>
        </div>
      </div>
    `}renderToolsTab(){let e=Vt(this.tools,"personal"),t=Vt(this.tools,"knowledge"),i=Vt(this.tools,this.toolProfile),s=i.filter(p=>(p.scope??"agent")!=="admin"),a=i.filter(p=>p.scope==="admin"),d=(p,h)=>o`
      <div class="card">
        <h2>
          <span>${p}</span>
          <span class="badge">${h.length}</span>
        </h2>
        ${h.length?o`<div class="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Tool</th>
                    <th>Safety Badges</th>
                    <th>Description</th>
                  </tr>
                </thead>
                <tbody>
                  ${h.map(u=>o`
                    <tr>
                      <td class="mono">${u.name}</td>
                      <td>
                        <div class="badge-row">
                          <span class="badge ${u.scope==="admin"?"admin":"accent"}"
                            >${u.scope??"agent"}</span
                          >
                          ${u.annotations?.readOnlyHint?o`<span class="badge ok">read-only</span>`:c}
                          ${u.annotations?.destructiveHint?o`<span class="badge bad">destructive</span>`:c}
                          ${u.annotations?.idempotentHint?o`<span class="badge">idempotent</span>`:c}
                          ${u._meta?.ui?.resourceUri?o`<span class="badge accent">mcp-app</span>`:c}
                        </div>
                      </td>
                      <td class="muted">${u.description??""}</td>
                    </tr>
                  `)}
                </tbody>
              </table>
            </div>`:o`<div class="muted">None exposed for this token.</div>`}
      </div>
    `,l=this.toolProfile==="personal"?"Compact surface AI clients receive via ?profile=personal.":this.toolProfile==="knowledge"?"Personal tools plus events, validation, blobs, and SQL queries.":"Every tool exposed by the active server.";return o`
      <div class="tool-profile-bar" role="group" aria-label="Tool profile filter">
        <div class="segmented">
          <button
            type="button"
            class="seg-btn"
            data-tool-profile="personal"
            aria-pressed=${this.toolProfile==="personal"?"true":"false"}
            @click=${()=>{this.toolProfile="personal"}}
          >
            Personal (Claude/Codex · ${e.length})
          </button>
          <button
            type="button"
            class="seg-btn"
            data-tool-profile="knowledge"
            aria-pressed=${this.toolProfile==="knowledge"?"true":"false"}
            @click=${()=>{this.toolProfile="knowledge"}}
          >
            Knowledge (${t.length})
          </button>
          <button
            type="button"
            class="seg-btn"
            data-tool-profile="all"
            aria-pressed=${this.toolProfile==="all"?"true":"false"}
            @click=${()=>{this.toolProfile="all"}}
          >
            All (${this.tools.length})
          </button>
        </div>
        <span class="tool-profile-hint">${l}</span>
      </div>
      ${d("Agent Scope Tools",s)}
      ${a.length?d("Admin Scope Tools",a):c}
    `}renderAgentsTab(){let e=new Map((this.agentUsage?.rows??[]).map(t=>[t.group.agent??"",t]));return o`
      <div class="card">
        <h2>
          <span>Agent Profiles</span>
          <span class="badge">${this.agents.length}</span>
        </h2>
        ${this.agentUsageNotice?o`<p class="muted">${this.agentUsageNotice}</p>`:c}
        ${this.agents.length?o`<div class="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Agent</th>
                    <th>Harness / Model</th>
                    <th>Skills</th>
                    <th>30d Runs</th>
                    <th>Cost (USD)</th>
                  </tr>
                </thead>
                <tbody>
                  ${this.agents.map(t=>{let i=String(t.frontmatter.id??t.page_id),s=String(t.frontmatter.harness??"default"),a=String(t.frontmatter.model??""),d=Array.isArray(t.frontmatter.skills)?t.frontmatter.skills.map(String).join(", "):"",l=e.get(`agent:${i}`);return o`
                      <tr>
                        <td class="mono">${i}</td>
                        <td>${[s,a].filter(Boolean).join(" \xB7 ")}</td>
                        <td class="mono">${d}</td>
                        <td>${l?`${l.runs} runs`:"\u2014"}</td>
                        <td>${l?`$${l.cost_usd.toFixed(2)}`:"\u2014"}</td>
                      </tr>
                    `})}
                </tbody>
              </table>
            </div>`:o`<div class="empty">No agent profiles configured.</div>`}
      </div>
    `}renderRuntimesTab(){return o`
      <div class="card">
        <h2>
          <span>Registered Runtimes</span>
          <button
            type="button"
            class="action secondary"
            @click=${()=>void this.loadTab("runtimes",!0)}
          >
            Refresh
          </button>
        </h2>
        ${this.runtimes.length?o`<div class="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Runner</th>
                    <th>Status</th>
                    <th>Harnesses</th>
                    <th>Labels</th>
                    <th>Active Runs</th>
                    ${this.caps?.isAdmin?o`<th>Version</th>`:c}
                  </tr>
                </thead>
                <tbody>
                  ${this.runtimes.map(e=>{let t=e.status==="online"?"ok":e.status==="stale"?"warn":"bad";return o`
                      <tr>
                        <td class="mono">${e.runner_id}</td>
                        <td><span class="badge ${t}">${e.status}</span></td>
                        <td>
                          <div class="badge-row">
                            ${e.harnesses.map(i=>o`<span class="badge ${i.available===!1?"bad":""}"
                                >${i.name}${i.version?` ${i.version}`:""}${i.available===!1?" (unavailable)":""}</span
                              >`)}
                          </div>
                        </td>
                        <td class="mono">${e.labels.join(", ")}</td>
                        <td>${e.live_runs}${e.max_concurrent?` / ${e.max_concurrent}`:""}</td>
                        ${this.caps?.isAdmin?o`<td class="mono">${e.version??"\u2014"}</td>`:c}
                      </tr>
                    `})}
                </tbody>
              </table>
            </div>`:o`<div class="empty">No runtimes reporting yet.</div>`}
      </div>
    `}renderBackendsTab(){let e=new Map(this.endpointProbes.map(a=>[a.name,a])),t=this.queryResult?.rows??[],i=t.slice(0,_n),s=this.queryResult?.schema?.map(a=>a.name)??(i[0]?Object.keys(i[0]):[]);return o`
      <div class="grid-two">
        <div class="card">
          <h3>
            <span>Credentials (names only)</span>
            <span class="badge admin">admin</span>
          </h3>
          ${this.credentials.length?o`<table>
                <thead><tr><th>Name</th><th>Connector</th><th>Created By</th></tr></thead>
                <tbody>
                  ${this.credentials.map(a=>o`<tr>
                      <td class="mono">${a.name}</td>
                      <td><span class="badge">${a.connector}</span></td>
                      <td class="muted">${a.created_by??"\u2014"}</td>
                    </tr>`)}
                </tbody>
              </table>`:o`<div class="muted">No credentials registered.</div>`}
        </div>

        <div class="card">
          <h3>
            <span>Subscribed Skill Packs</span>
            <span class="badge">${this.packs.length}</span>
          </h3>
          ${this.packs.length?o`<table>
                <thead><tr><th>Pack</th><th>Version</th><th>Hash</th></tr></thead>
                <tbody>
                  ${this.packs.map(a=>o`<tr>
                      <td class="mono">${a.pack_id}</td>
                      <td>${a.version}</td>
                      <td class="mono muted">${a.content_hash??"\u2014"}</td>
                    </tr>`)}
                </tbody>
              </table>`:o`<div class="muted">No packs subscribed.</div>`}
        </div>
      </div>

      <div class="card">
        <h3>
          <span>Remote OpenAPI / MCP Endpoints</span>
          <button
            type="button"
            class="action secondary"
            data-action="probe-endpoints"
            ?disabled=${this.probingEndpoints}
            @click=${()=>void this.runEndpointProbe()}
          >
            ${this.probingEndpoints?"Probing\u2026":"Probe endpoints"}
          </button>
        </h3>
        ${this.endpoints.length?o`<div class="table-wrap">
              <table>
                <thead><tr><th>Name</th><th>Kind</th><th>Base URL</th><th>Auth</th><th>Probe</th></tr></thead>
                <tbody>
                  ${this.endpoints.map(a=>{let d=e.get(a.name);return o`<tr>
                      <td class="mono">${a.name}</td>
                      <td><span class="badge">${a.kind}</span></td>
                      <td class="mono">${a.base_url}</td>
                      <td>${a.auth_scheme}${a.secret_kind?` (${a.secret_kind})`:""}</td>
                      <td>
                        ${d?o`<span class="badge ${d.status==="ok"?"ok":"bad"}"
                              >${d.status}${d.detail?` \xB7 ${d.detail}`:""}</span
                            >`:o`<span class="muted">not probed</span>`}
                      </td>
                    </tr>`})}
                </tbody>
              </table>
            </div>`:o`<div class="muted">No remote endpoints registered.</div>`}
      </div>

      <div class="card">
        <h3>
          <span>SQL View Binding Drift</span>
          <button
            type="button"
            class="action secondary"
            data-action="probe-bindings"
            ?disabled=${this.probingBindings}
            @click=${()=>void this.runBindingProbe()}
          >
            ${this.probingBindings?"Checking\u2026":"Validate bindings"}
          </button>
        </h3>
        ${this.bindingProbes.length?o`<div class="table-wrap">
              <table>
                <thead><tr><th>Page</th><th>View</th><th>Status</th><th>Detail</th></tr></thead>
                <tbody>
                  ${this.bindingProbes.map(a=>o`<tr>
                      <td class="mono">${a.page_id}</td>
                      <td class="mono">${a.view}</td>
                      <td><span class="badge ${a.status==="ok"?"ok":"warn"}">${a.status}</span></td>
                      <td class="muted">${a.detail??""}</td>
                    </tr>`)}
                </tbody>
              </table>
            </div>`:o`<div class="muted">Click "Validate bindings" to check SQL view schema health.</div>`}
      </div>

      <div class="card">
        <h3><span>Query Instance Runner</span><span class="badge">max ${_n} rows</span></h3>
        <div class="query-form">
          <input
            class="field mono"
            aria-label="Query reference"
            placeholder="query reference"
            .value=${this.queryRef}
            @input=${a=>{this.queryRef=a.target.value}}
          />
          <input
            class="field mono"
            aria-label="Query parameters JSON"
            placeholder="{}"
            .value=${this.queryParamsText}
            @input=${a=>{this.queryParamsText=a.target.value}}
          />
          <button
            type="button"
            class="action"
            data-action="run-query"
            ?disabled=${this.runningQuery}
            @click=${()=>void this.runQueryInstance()}
          >
            ${this.runningQuery?"Running\u2026":"Run query"}
          </button>
        </div>
        ${this.queryError?o`<div class="error-box">${this.queryError}</div>`:c}
        ${this.queryResult?o`<div class="table-wrap">
              <table>
                <thead>
                  <tr>
                    ${s.map(a=>o`<th class="mono">${a}</th>`)}
                  </tr>
                </thead>
                <tbody>
                  ${i.map(a=>o`<tr>
                      ${s.map(d=>o`<td class="mono">${String(a[d]??"")}</td>`)}
                    </tr>`)}
                </tbody>
              </table>
              ${t.length>_n||this.queryResult.truncated?o`<div class="muted">
                    Showing ${i.length} of ${t.length} rows (truncated for display).
                  </div>`:c}
            </div>`:c}
      </div>
    `}renderWebhooksTab(){return o`
      <div class="card">
        <h2>
          <span>Outbound Webhook Deliveries</span>
          <span class="badge ${this.webhookConfigured?"ok":"warn"}"
            >${this.webhookConfigured?"configured":"not configured"}</span
          >
        </h2>
        ${this.webhookDeliveries.length?o`<div class="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Event ID</th>
                    <th>Timestamp</th>
                    <th>Status</th>
                    <th>HTTP</th>
                    <th>Detail</th>
                  </tr>
                </thead>
                <tbody>
                  ${this.webhookDeliveries.map(e=>o`<tr>
                      <td class="mono">${e.event_id}</td>
                      <td class="mono muted">${cl(e.at_ms)}</td>
                      <td><span class="badge ${e.ok?"ok":"bad"}">${e.ok?"ok":"failed"}</span></td>
                      <td class="mono">${e.http_status??"\u2014"}</td>
                      <td class="muted">${e.error??""}</td>
                    </tr>`)}
                </tbody>
              </table>
            </div>`:o`<div class="empty">No webhook deliveries recorded yet.</div>`}
      </div>
      <div class="card">
        <h3><span>Shadow & Remote Backend Metadata</span><span class="badge">read-only</span></h3>
        <dl class="kv-list">
          <dt>Subject</dt>
          <dd class="mono">${this.caps?.subject??"local"}</dd>
          <dt>Tenant</dt>
          <dd class="mono">${this.caps?.tenant??"default"}</dd>
          <dt>Admin</dt>
          <dd>${this.caps?.isAdmin?"yes":"no"}</dd>
          <dt>Available Tools</dt>
          <dd>${this.caps?.availableTools.length??0}</dd>
        </dl>
      </div>
    `}render(){let e=this.visibleTabs(),t=e.some(i=>i.id===this.activeTab)?this.activeTab:"markdown";return o`
      <header class="shell-header">
        <div class="brand">
          <span>Escurel Inspector</span>
          ${this.caps?.isAdmin?o`<span class="badge admin">admin</span>`:o`<span class="badge">solo</span>`}
        </div>
        <div class="meta" title=${[this.caps?.subject??"offline",this.caps?.tenant].filter(Boolean).join(" \xB7 ")}>
          <span class="meta-subject mono">${this.caps?.subject??"offline"}</span>
          ${this.caps?.tenant?o`<span class="meta-tenant">· ${this.caps.tenant}</span>`:c}
        </div>
      </header>
      <nav class="tabs" role="tablist" aria-label="Inspector views">
        ${e.map(i=>o`<button
            type="button"
            role="tab"
            class="tab"
            data-tab=${i.id}
            aria-selected=${t===i.id?"true":"false"}
            @click=${()=>this.selectTab(i.id)}
          >
            ${i.label}
          </button>`)}
      </nav>
      <main class="shell-body">
        ${this.error?o`<div class="error-box">${this.error}</div>`:c}
        ${this.loading&&!this.caps?o`<div class="empty">Loading capabilities…</div>`:t==="markdown"?this.renderMarkdownTab():t==="tools"?this.renderToolsTab():t==="agents"?this.renderAgentsTab():t==="runtimes"?this.renderRuntimesTab():t==="backends"?this.renderBackendsTab():this.renderWebhooksTab()}
      </main>
    `}};g([k({attribute:!1})],N.prototype,"transport",2),g([k({type:String})],N.prototype,"activeTab",2),g([k({type:String})],N.prototype,"markdownSource",2),g([k({type:String})],N.prototype,"initialQueryRef",2),g([k({type:String})],N.prototype,"defaultToolProfile",2),g([m()],N.prototype,"caps",2),g([m()],N.prototype,"loading",2),g([m()],N.prototype,"error",2),g([m()],N.prototype,"resolvedLinks",2),g([m()],N.prototype,"tools",2),g([m()],N.prototype,"toolProfile",2),g([m()],N.prototype,"agents",2),g([m()],N.prototype,"agentUsage",2),g([m()],N.prototype,"agentUsageNotice",2),g([m()],N.prototype,"runtimes",2),g([m()],N.prototype,"credentials",2),g([m()],N.prototype,"endpoints",2),g([m()],N.prototype,"endpointProbes",2),g([m()],N.prototype,"bindingProbes",2),g([m()],N.prototype,"packs",2),g([m()],N.prototype,"queryRef",2),g([m()],N.prototype,"queryParamsText",2),g([m()],N.prototype,"queryResult",2),g([m()],N.prototype,"queryError",2),g([m()],N.prototype,"probingEndpoints",2),g([m()],N.prototype,"probingBindings",2),g([m()],N.prototype,"runningQuery",2),g([m()],N.prototype,"webhookConfigured",2),g([m()],N.prototype,"webhookDeliveries",2);customElements.get("escurel-inspector-shell")||customElements.define("escurel-inspector-shell",N);var K=class extends P{constructor(){super(...arguments);this.open=!1;this.skill="";this.pageId="";this.mode="run";this.skills=[];this.selectedSkill="";this.selectedPageId="";this.selectedMode="run";this.targetSelection={};this.titleInput="";this.bodyInput="";this.pageSuggestions=[];this.loadedSuggestionsSkill="";this.submitting=!1;this.errorMessage=""}static{this.styles=[B,M`
      :host {
        display: none;
      }
      :host([open]) {
        display: contents;
      }
      dialog::backdrop {
        background: color-mix(in srgb, var(--vscode-foreground, #0f172a) 28%, transparent);
      }
      .dialog {
        width: min(460px, calc(100vw - 32px));
        max-height: calc(100vh - 32px);
        overflow: auto;
        background: var(--vscode-editor-background, #ffffff);
        color: var(--vscode-foreground, #0f172a);
        border: 1px solid var(--escurel-border);
        border-radius: 11px;
        box-shadow: 0 18px 48px color-mix(in srgb, var(--vscode-foreground, #0f172a) 18%, transparent);
        padding: 16px 18px;
        box-sizing: border-box;
        display: flex;
        flex-direction: column;
        gap: 12px;
      }
      .header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
      }
      .header h2 {
        margin: 0;
        font-size: 1.05em;
        font-weight: 600;
      }
      .close-btn {
        width: 26px;
        height: 26px;
        padding: 0;
        border: none;
        border-radius: 6px;
        background: transparent;
        color: var(--escurel-muted);
        font-size: 16px;
        line-height: 1;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        cursor: pointer;
      }
      .close-btn:hover {
        background: var(--vscode-list-hoverBackground, #f1f5f9);
        color: var(--vscode-foreground, #0f172a);
      }
      .form-grid {
        display: grid;
        grid-template-columns: 64px minmax(0, 1fr);
        gap: 10px 10px;
        align-items: center;
      }
      .form-grid > label {
        font-size: 0.86em;
        font-weight: 500;
        color: var(--escurel-muted);
        white-space: nowrap;
      }
      .form-grid .target-label {
        align-self: start;
        padding-top: 6px;
      }
      input[type='text'],
      select,
      textarea {
        font: inherit;
        padding: 6px 8px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, #ffffff);
        color: var(--vscode-input-foreground, #0f172a);
        box-sizing: border-box;
        width: 100%;
      }
      input[type='text']:focus-visible,
      select:focus-visible,
      textarea:focus-visible {
        outline: 2px solid color-mix(in srgb, var(--vscode-focusBorder, #0b4f4a) 35%, transparent);
        outline-offset: 0;
        border-color: var(--vscode-focusBorder, #0b4f4a);
      }
      textarea {
        min-height: 64px;
        resize: vertical;
      }
      .segmented {
        display: inline-grid;
        grid-template-columns: 1fr 1fr;
        padding: 2px;
        border-radius: 7px;
        background: var(--vscode-sideBar-background, #f8fafc);
        border: 1px solid var(--escurel-border);
        width: 100%;
        box-sizing: border-box;
      }
      .segmented button {
        border: 1px solid transparent;
        background: transparent;
        color: var(--escurel-muted);
        font-size: 0.9em;
        font-weight: 500;
        padding: 4px 10px;
        border-radius: 5px;
        cursor: pointer;
      }
      .segmented button[aria-pressed='true'] {
        background: var(--vscode-editor-background, #ffffff);
        border-color: var(--escurel-border);
        color: var(--vscode-foreground, #0f172a);
        font-weight: 600;
        box-shadow: 0 1px 2px color-mix(in srgb, #0f172a 7%, transparent);
      }
      details.note-disclosure {
        border-top: 1px solid var(--escurel-border);
        padding-top: 8px;
      }
      details.note-disclosure > summary {
        cursor: pointer;
        font-size: 0.86em;
        color: var(--escurel-muted);
        user-select: none;
      }
      .note-fields {
        margin-top: 8px;
        display: flex;
        flex-direction: column;
        gap: 8px;
      }
      .note-field {
        display: flex;
        flex-direction: column;
        gap: 4px;
      }
      .note-field label {
        font-size: 0.8em;
        font-weight: 500;
        color: var(--escurel-muted);
      }
      .banner {
        padding: 8px 10px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        font-size: 0.88em;
      }
      .banner.error {
        color: var(--vscode-errorForeground);
        background: color-mix(in srgb, currentColor 10%, transparent);
        border-color: color-mix(in srgb, currentColor 32%, transparent);
      }
      .banner.ok {
        color: var(--vscode-charts-green);
        background: color-mix(in srgb, currentColor 10%, transparent);
        border-color: color-mix(in srgb, currentColor 32%, transparent);
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }
      .footer {
        display: flex;
        justify-content: flex-end;
        gap: 8px;
        border-top: 1px solid var(--escurel-border);
        padding-top: 10px;
      }
      button {
        font: inherit;
        padding: 5px 12px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground);
        cursor: pointer;
      }
      button.primary {
        background: var(--vscode-button-background);
        color: var(--vscode-button-foreground);
        border-color: transparent;
        font-weight: 500;
      }
      button.link {
        background: none;
        border: none;
        padding: 0;
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
      }
      button:disabled {
        opacity: 0.55;
        cursor: not-allowed;
      }
    `]}get effectiveRuntimes(){return this.loadedRuntimes??this.runtimes??[]}get activeSkillObj(){return this.skills.find(e=>e.id===this.selectedSkill)}willUpdate(e){e.has("open")&&this.open&&(this.selectedSkill=this.skill,this.selectedPageId=this.pageId,this.selectedMode=this.mode,this.targetSelection={},this.errorMessage="",this.confirmation=void 0,this.titleInput="",this.bodyInput="",this.loadedRuntimes=void 0,this.transport?.listRuntimes&&this.refreshRuntimes()),e.has("skill")&&this.open&&(this.selectedSkill=this.skill),e.has("pageId")&&this.open&&(this.selectedPageId=this.pageId),e.has("mode")&&this.open&&(this.selectedMode=this.mode)}async refreshRuntimes(){if(this.transport?.listRuntimes)try{let e=await this.transport.listRuntimes();this.loadedRuntimes=e.runtimes??[]}catch{this.loadedRuntimes=this.runtimes??[]}}disconnectedCallback(){let e=this.renderRoot.querySelector("dialog");e?.open&&e.close(),super.disconnectedCallback()}updated(e){if(e.has("open")){if(this.open){this.opener=pl();let t=this.renderRoot.querySelector("dialog");t&&!t.open&&t.showModal(),this.renderRoot.querySelector("#trigger-skill")?.focus()}else if(this.opener){let t=this.opener;this.opener=void 0,t.isConnected&&t.getClientRects().length>0&&t.focus()}}}close(){let e=this.renderRoot.querySelector("dialog");e?.open&&e.close(),this.open&&(this.open=!1,this.dispatchEvent(new CustomEvent("escurel-close",{bubbles:!0,composed:!0})))}onDialogClick(e){let t=e.currentTarget;if(e.target!==t)return;let i=t.getBoundingClientRect();e.clientX>=i.left&&e.clientX<=i.right&&e.clientY>=i.top&&e.clientY<=i.bottom||this.close()}emitStartRunner(){this.opener=void 0,this.close(),this.dispatchEvent(new CustomEvent("escurel-start-runner",{bubbles:!0,composed:!0}))}emitJumpToRun(){let e=this.confirmation;e&&(this.opener=void 0,this.close(),this.dispatchEvent(new CustomEvent("escurel-open-run",{detail:{eventId:e.eventId,...e.runId?{runId:e.runId}:{},skill:e.skill,...e.pageId?{pageId:e.pageId}:{}},bubbles:!0,composed:!0})))}async submit(){if(!this.transport?.captureEvent){this.errorMessage="This transport does not support capturing trigger events.";return}let e=this.selectedSkill.trim();if(!e){this.errorMessage="Choose a skill to run.";return}let t=te(this.activeSkillObj,this.targetSelection,this.effectiveRuntimes);if(t.ctaMode==="disabled"){this.errorMessage=t.detail||t.summary;return}this.submitting=!0,this.errorMessage="";try{let i=ot({skill:e,...this.selectedPageId.trim()?{pageId:this.selectedPageId.trim()}:{},mode:this.selectedMode,...this.targetSelection.harness?{harness:this.targetSelection.harness}:{},...this.targetSelection.model?{model:this.targetSelection.model}:{},...this.targetSelection.thinking?{thinking:this.targetSelection.thinking}:{},...this.targetSelection.runnerId?{runnerId:this.targetSelection.runnerId}:{},...t.pinnedRunnerLabel?{runnerLabel:t.pinnedRunnerLabel}:{},...this.titleInput.trim()?{title:this.titleInput.trim()}:{},...this.bodyInput.trim()?{body:this.bodyInput.trim()}:{}}),s=await this.transport.captureEvent(i);this.confirmation={eventId:s.event_id,...s.run_id?{runId:s.run_id}:{},skill:e,pageId:this.selectedPageId.trim()},this.dispatchEvent(new CustomEvent("escurel-triggered",{detail:{eventId:s.event_id,...s.run_id?{runId:s.run_id}:{},skill:e,mode:this.selectedMode,harness:this.targetSelection.harness||void 0,model:this.targetSelection.model||void 0,thinking:this.targetSelection.thinking||void 0,runnerId:this.targetSelection.runnerId||void 0},bubbles:!0,composed:!0}))}catch(i){this.errorMessage=i instanceof Error?i.message:String(i)}finally{this.submitting=!1}}render(){if(!this.open)return c;let e=te(this.activeSkillObj,this.targetSelection,this.effectiveRuntimes),t=this.submitting?o`<span class="escurel-spinner" aria-hidden="true"></span>Queuing…`:e.ctaMode==="queue"?this.selectedMode==="plan"?"Queue Plan":"Queue":this.selectedMode==="plan"?"Make Plan":"Run";return this.selectedSkill&&this.loadedSuggestionsSkill!==this.selectedSkill&&queueMicrotask(()=>{let i=this.selectedSkill;!this.transport?.listInstances||!i||this.loadedSuggestionsSkill===i||(this.loadedSuggestionsSkill=i,this.transport.listInstances(i).then(s=>{this.loadedSuggestionsSkill===i&&(this.pageSuggestions=(s.instances??[]).slice(0,50).map(a=>({pageId:a.page_id,label:typeof a.frontmatter?.title=="string"&&a.frontmatter.title.trim()||typeof a.frontmatter?.name=="string"&&a.frontmatter.name.trim()||a.page_id.replace(/\\/g,"/").split("/").pop()?.replace(/\.md$/i,"")||a.page_id})))}).catch(()=>{this.loadedSuggestionsSkill===i&&(this.pageSuggestions=[])}))}),o`
      <dialog
        class="dialog"
        aria-labelledby="trigger-title"
        @click=${this.onDialogClick}
        @cancel=${i=>{i.preventDefault(),this.close()}}
      >
        <div class="header">
          <h2 id="trigger-title">Run Skill</h2>
          <button
            type="button"
            class="close-btn"
            data-action="close"
            aria-label="Close"
            @click=${()=>this.close()}
          >
            ×
          </button>
        </div>

        <div class="form-grid">
          <label for="trigger-skill">Skill</label>
          ${this.skills.length?o`<select
                id="trigger-skill"
                name="skill"
                .value=${this.selectedSkill}
                @change=${i=>{this.selectedSkill=i.target.value}}
              >
                <option value="" ?selected=${this.selectedSkill===""}>Select a skill…</option>
                ${this.selectedSkill&&!this.skills.some(i=>i.id===this.selectedSkill)?o`<option value=${this.selectedSkill} ?selected=${!0}>
                      ${this.selectedSkill}
                    </option>`:c}
                ${this.skills.map(i=>o`<option value=${i.id} ?selected=${i.id===this.selectedSkill}>
                      ${i.title??i.id}
                    </option>`)}
              </select>`:o`<input
                id="trigger-skill"
                name="skill"
                type="text"
                placeholder="vendor"
                .value=${this.selectedSkill}
                @input=${i=>{this.selectedSkill=i.target.value}}
              />`}

          <label for="trigger-page">Record</label>
          <div>
            <input
              id="trigger-page"
              name="pageId"
              type="text"
              list="trigger-page-options"
              placeholder="Search or choose a record… (optional)"
              .value=${this.selectedPageId}
              @input=${i=>{this.selectedPageId=i.target.value}}
            />
            ${this.pageSuggestions.length?o`<datalist id="trigger-page-options">
                  ${this.pageSuggestions.map(i=>o`<option value=${i.pageId}>${i.label}</option>`)}
                </datalist>`:c}
          </div>

          <label>Mode</label>
          <div class="segmented" role="group" aria-label="Execution mode">
            <button
              type="button"
              data-mode="run"
              aria-pressed=${this.selectedMode==="run"?"true":"false"}
              @click=${()=>{this.selectedMode="run"}}
            >
              Run
            </button>
            <button
              type="button"
              data-mode="plan"
              aria-pressed=${this.selectedMode==="plan"?"true":"false"}
              @click=${()=>{this.selectedMode="plan"}}
            >
              Plan
            </button>
          </div>

          <label class="target-label">Target</label>
          <escurel-run-target
            .skill=${this.activeSkillObj}
            .runtimes=${this.effectiveRuntimes}
            .selection=${this.targetSelection}
            @escurel-target-change=${i=>{this.targetSelection=i.detail.selection}}
            @escurel-start-runner=${i=>{i.stopPropagation(),this.emitStartRunner()}}
          ></escurel-run-target>
        </div>

        <details class="note-disclosure">
          <summary>Add note or custom title</summary>
          <div class="note-fields">
            <div class="note-field">
              <label for="trigger-title-input">Event title (optional)</label>
              <input
                id="trigger-title-input"
                name="title"
                type="text"
                placeholder="Defaults to target record"
                .value=${this.titleInput}
                @input=${i=>{this.titleInput=i.target.value}}
              />
            </div>
            <div class="note-field">
              <label for="trigger-body-input">Note / instructions (optional)</label>
              <textarea
                id="trigger-body-input"
                name="body"
                placeholder="Optional context for the agent…"
                .value=${this.bodyInput}
                @input=${i=>{this.bodyInput=i.target.value}}
              ></textarea>
            </div>
          </div>
        </details>

        ${this.errorMessage?o`<div class="banner error" role="alert">${this.errorMessage}</div>`:c}

        ${this.confirmation?o`<div class="banner ok" role="status">
              <span>Queued event <strong>${this.confirmation.eventId}</strong>.</span>
              <button
                type="button"
                class="link"
                data-action="jump-run"
                @click=${()=>this.emitJumpToRun()}
              >
                Jump to run →
              </button>
            </div>`:c}

        <div class="footer">
          <button type="button" @click=${()=>this.close()}>Cancel</button>
          <button
            type="button"
            class=${e.ctaMode==="queue"?"":"primary"}
            data-action="submit"
            ?disabled=${this.submitting||e.ctaMode==="disabled"}
            @click=${()=>void this.submit()}
          >
            ${t}
          </button>
        </div>
      </dialog>
    `}};g([k({type:Boolean,reflect:!0})],K.prototype,"open",2),g([k({attribute:!1})],K.prototype,"transport",2),g([k({type:String})],K.prototype,"skill",2),g([k({type:String})],K.prototype,"pageId",2),g([k({type:String})],K.prototype,"mode",2),g([k({attribute:!1})],K.prototype,"skills",2),g([k({attribute:!1})],K.prototype,"runtimes",2),g([m()],K.prototype,"loadedRuntimes",2),g([m()],K.prototype,"selectedSkill",2),g([m()],K.prototype,"selectedPageId",2),g([m()],K.prototype,"selectedMode",2),g([m()],K.prototype,"targetSelection",2),g([m()],K.prototype,"titleInput",2),g([m()],K.prototype,"bodyInput",2),g([m()],K.prototype,"pageSuggestions",2),g([m()],K.prototype,"submitting",2),g([m()],K.prototype,"errorMessage",2),g([m()],K.prototype,"confirmation",2);function pl(){let n=document.activeElement;for(;n?.shadowRoot?.activeElement;)n=n.shadowRoot.activeElement;return n instanceof HTMLElement&&n!==document.body?n:void 0}customElements.get("escurel-trigger-dialog")||customElements.define("escurel-trigger-dialog",K);function Sn(n){return n.length>6?n.slice(-6):n}function Ys(n,r){return r==="failed"||r==="dead_letter"||r==="error"?"failed":n==="run"?"run":n==="event"?"event":"neutral"}function hl(n){switch(n.trim().toLowerCase()){case"running":return[{action:"cancel",label:"Cancel run",hint:"Stops the run. Work already done is kept.",enabled:!0}];case"planned":return[{action:"approve",label:"Approve plan",hint:"Runs the plan the agent wrote.",enabled:!0}];case"failed":return[{action:"retry",label:"Retry",hint:"Starts a new run. This attempt stays in history.",enabled:!0}];case"dead_letter":return[{action:"retry",label:"Retry",hint:"Starts a new run. This attempt stays in history.",enabled:!0},{action:"requeue",label:"Requeue",hint:"Puts the original event back in the queue.",enabled:!0}];case"cancelled":return[{action:"retry",label:"Retry",hint:"Starts a new run. This attempt stays in history.",enabled:!0}];default:return[]}}function gl(n){for(let r of n){let e=r.provenance?.manual;if(typeof e?.harness=="string"&&e.harness.trim())return e.harness.trim()}}function fl(n,r){if(typeof n?.skill=="string"&&n.skill.trim()&&!n.skill.startsWith("escurel:"))return n.skill.trim();for(let e of r){let t=e.provenance?.runner;if(typeof t?.skill=="string"&&t.skill.trim()&&!t.skill.startsWith("escurel:"))return t.skill.trim()}for(let e of r)if(e.label_skill&&!e.label_skill.startsWith("escurel:"))return e.label_skill}function Rn(n){let r=new Map;for(let t of n)r.set(t.id,t);let e=new Map;for(let t of n){if(t.type!=="event")continue;let i=typeof t.approved_plan_run_id=="string"&&t.approved_plan_run_id.trim()?t.approved_plan_run_id.trim():void 0;if(!i)continue;let s=n.find(a=>a.type==="run"&&(a.parent===t.id||a.approved_plan_run_id===i));e.set(i,{approvalEventId:t.id,...s?{executingRunId:s.id}:{}})}for(let t of n){if(t.type!=="run")continue;let i=typeof t.approved_plan_run_id=="string"&&t.approved_plan_run_id.trim()?t.approved_plan_run_id.trim():void 0;if(!i)continue;let s=e.get(i);s?s.executingRunId||(s.executingRunId=t.id):e.set(i,{approvalEventId:t.parent??"",executingRunId:t.id})}return e}function ml(n,r,e,t=[]){let i=e.find(w=>w.id===n&&w.type==="run"),s=Vi(i,r),a=Rn(e),d=s.status.trim().toLowerCase()==="planned"&&a.has(n),l=fl(i,r),p=s.harness??gl(r),h=s.runnerId?t.find(w=>w.runner_id===s.runnerId):void 0,u=h?Tt(h):void 0,v=st(t),f=ci({status:s.status,harness:p,heldBy:v.harnesses.length?{harnesses:v.harnesses}:void 0}),x=s.startedAt??pe(r.find(w=>w.title==="run-started")?.at)??pe(i?.at)??s.attempts[0]?.startedAt,y=s.finishedAt??pe(r.find(w=>w.title==="run-finished")?.at);return{...s,runId:n,...l?{skill:l}:{},...p?{harness:p}:{},...u?{runnerDisplayName:u}:{},...x?{startedAt:x}:{},...y?{finishedAt:y}:{},controls:d?[]:hl(s.status),...f?{steer:f}:{}}}function Js(n){return n==="run"?"run":n==="changeset"?"changeset":n==="draft"?"draft":"event"}function vl(n,r,e){return n==="run"?{open:"run",runId:r.id}:n==="draft"?{open:"review",draftId:r.id}:n==="changeset"?{open:"review",changesetId:r.id}:{open:"thread",rootEventId:e}}var Xs={event:"Event",run:"Run",changeset:"Changeset",draft:"Draft"};function bl(n,r,e,t){return typeof r.title=="string"&&r.title.trim()?r.title:n==="run"?`${e??"Run"} \xB7 ${Sn(r.id)}`:t?W(t):n==="event"?r.id:`${Xs[n]} \xB7 ${Sn(r.id)}`}function xl(n,r,e=new Set){let t=Rn(r),i=new Map;for(let $ of r)i.set($.id,$);let s=new Map;for(let $ of r){if($.type!=="draft")continue;let I=[$.target_page_id,$.produced_instance].find(L=>typeof L=="string"&&L.trim()!=="");if(!I)continue;let A;if(typeof $.run_id=="string"&&$.run_id.trim())A=$.run_id.trim();else if($.parent){let L=i.get($.parent);L?.type==="run"?A=L.id:L?.type==="changeset"&&(typeof L.run_id=="string"&&L.run_id.trim()?A=L.run_id.trim():L.parent&&i.get(L.parent)?.type==="run"&&(A=L.parent))}if(A){let L=s.get(A)??new Set;L.add(I),s.set(A,L)}}let a=[...r];for(let $ of r){if($.type!=="run"||($.state??"").toLowerCase()!=="processed")continue;let I=typeof $.produced_instance=="string"&&$.produced_instance.trim()?$.produced_instance.trim():void 0;I&&(s.get($.id)?.has(I)||a.push({id:`page:${$.id}:${I}`,type:"draft",parent:$.id,state:"promoted",title:W(I),skill:jr(I),target_page_id:I,produced_instance:I,_synthetic_page:!0}))}let d=new Map;for(let $ of a)d.set($.id,$);let l=new Map;for(let $ of a){let I=$.parent&&d.has($.parent)?$.parent:null;if(I){let A=l.get(I)??[];A.push($.id),l.set(I,A)}}let p=new Map,h=($,I=new Set)=>{if(p.has($))return p.get($);if(I.has($))return 0;I.add($);let A=d.get($)?.parent,L=A&&d.has(A)?h(A,I)+1:0;return p.set($,L),L},u=$=>{let I=new Set([$]),A=d.get($)?.parent;for(;A&&d.has(A)&&!I.has(A);){if(e.has(A))return!0;I.add(A),A=d.get(A)?.parent}return!1},v=$=>{let I=d.get($);if(I&&Js(I.type)==="run"){let A=(I.state??"").toLowerCase();return A==="running"?"claimed":t.has($)||["processed","done","succeeded","failed","dead_letter","cancelled","approved"].includes(A)?"processed":void 0}},f=($,I=new Set)=>{if(I.has($))return;I.add($);let A=l.get($)??[];for(let L of A){let j=v(L);if(j==="processed")return"processed";let S=f(L,I);if(S==="processed")return"processed";if(j==="claimed"||S==="claimed")return"claimed"}},x=a.map($=>{let I=Js($.type),A=$.parent&&d.has($.parent)?$.parent:null,L=l.get($.id)??[],j=$._synthetic_page===!0,S=[$.produced_instance,$.instance_page_id,$.target_page_id].find(ee=>typeof ee=="string"&&ee.trim()!==""),V=typeof $.skill=="string"&&$.skill.trim()?$.skill.trim():typeof $.label_skill=="string"&&$.label_skill.trim()?$.label_skill.trim():S&&I==="draft"?jr(S):void 0,ae=bl(I,$,V,S),ge=[];if(j)ge.push("Applied directly");else{V&&!ae.startsWith(V)&&ge.push(V);let ee=re($.at??$.started_at??$.created_at);ee&&ge.push(ee)}let Q=$.state??null;if(I==="run"&&(Q??"").toLowerCase()==="planned"&&t.has($.id))Q="approved";else if(I==="event"&&(!Q||["inbox","waiting","queued"].includes(Q.toLowerCase()))){let ee=f($.id);ee==="processed"?Q="processed":ee==="claimed"&&(Q="claimed")}let mt=A!==null&&d.get(A)?.type==="changeset",et=qs(I,Q,mt),tt=et?"needs-you":j?"normal":Vs(I,Q),We=L.map(ee=>d.get(ee)).filter(ee=>ee?.type==="draft"),qt=typeof $.drafts=="number"?$.drafts:We.length,Dn=I==="changeset"?{...typeof $.author=="string"&&$.author.trim()?{author:$.author.trim()}:{},...We[0]?.created_at&&typeof We[0].created_at=="string"?{at:We[0].created_at}:{},drafts:We.map(ee=>({id:ee.id,title:W(typeof ee.target_page_id=="string"?ee.target_page_id:"")||Sn(ee.id)}))}:void 0,Ln=I==="changeset"&&Q==="open"?{drafts:qt,changesetId:$.id}:I==="draft"&&Q==="open"&&!mt&&!$.changeset_id?{drafts:1,draftId:$.id}:void 0,ho=I==="draft"&&Q==="promoted"&&S?{open:"page",pageId:S}:vl(I,$,n),Bn=j?"applied":I==="run"?$.manual_mode==="plan"?"plan run":"run":I==="event"&&$.approved_plan_run_id?"approval":void 0;return{id:$.id,kind:I,parent:A,children:L,state:Q,tone:Ys(I,Q),title:ae,...Bn?{subtitle:Bn}:{},meta:ge,...V?{skill:V}:{},...S?{pageId:S}:{},...I==="run"?{runId:$.id}:{},...et?{needsYou:et}:{},emphasis:tt,...Dn?{changeset:Dn}:{},...Ln?{gate:Ln}:{},chips:Q?[{text:Q,tone:Ys(I,Q)}]:[],target:ho,collapsible:L.length>0}}),y=new Map;for(let $ of x){let I=h($.id),A=y.get(I)??[];A.push($),y.set(I,A)}let w=[...y.keys()].sort(($,I)=>$-I),b=240,_=48,T=22,E=32,z=48,O=$=>$.needsYou?172:$.emphasis==="compact"?64:132,X=[],F=new Map,se=[],ve=z+132;for(let $ of w){let I=y.get($)??[],A=E+$*(b+_),L=[...new Set(I.map(S=>S.kind!=="draft"?Xs[S.kind]:d.get(S.id)?._synthetic_page===!0?"Page":"Draft"))].join(" / ");I.some(S=>!u(S.id))&&se.push({label:L,x:A});let j=z;I.forEach(S=>{let V=u(S.id),ae=O(S),ge=j;V||(j+=ae+T);let Q={id:S.id,column:$,x:A,y:ge,width:b,height:ae,hidden:V};X.push(Q),F.set(S.id,Q),!V&&ge+ae>ve&&(ve=ge+ae)})}let be=[];for(let $ of x){if(!$.parent)continue;let I=F.get($.parent),A=F.get($.id);if(!I||!A||A.hidden)continue;let L=I.x+I.width,j=I.y+I.height/2,S=A.x,V=A.y+A.height/2,ae=(L+S)/2;be.push({from:I.id,to:A.id,path:`M ${L} ${j} C ${ae} ${j}, ${ae} ${V}, ${S} ${V}`,style:$.kind==="draft"?"promoted":"solid"})}let xe={};for(let $ of x){let I=h($.id),A=y.get(I)??[],L=A.findIndex(S=>S.id===$.id),j={};$.parent&&(j.back=$.parent),$.children[0]&&!e.has($.id)&&(j.next=$.children[0]),L>0&&A[L-1]&&(j.up=A[L-1].id),L>=0&&L+1<A.length&&A[L+1]&&(j.down=A[L+1].id),xe[$.id]=j}let Ze=Math.max(420,E*2+w.length*b+Math.max(0,w.length-1)*_),Ht=X[0]?.id??n,ue={rootEventId:n,nodes:x,columns:se.map($=>$.label),loadingMore:!1},Ve={nodes:X,wires:be,bounds:{width:Ze,height:Math.max(240,ve+32)},columnHeaders:se,lanes:[{index:0,y:z,height:Math.max(96,ve-z)}]};return{view:ue,layout:Ve,focus:{first:Ht,steps:xe}}}var q=class extends P{constructor(){super(...arguments);this.initialRunId="";this.hideHeader=!1;this.pushActive=!1;this.recentRuns=[];this.runFilter="";this.runnerPaused=!1;this.subTab="detail";this.loading=!1;this.discovered=!1;this.runIdInput="";this.runtimes=[];this.skills=[];this.triggerOpen=!1;this.runnerActionPending=!1;this.selectedThreadNodeId="";this.approving=!1;this.loadGeneration=0;this.refreshing=!1;this.pendingPushRefresh=!1;this.collapsed=new Set;this.livePollStartedAt=0;this.lastLiveSignature=""}static{this.styles=[B,M`
      :host {
        display: flex;
        flex-direction: column;
        height: 100%;
        min-height: 0;
        container-type: inline-size;
        background: var(--vscode-editor-background);
        color: var(--vscode-foreground);
        font-family: var(--vscode-font-family);
      }

      header.runs-header {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        padding: 10px 14px;
        background: var(--vscode-sideBar-background);
        border-bottom: 1px solid var(--escurel-border);
      }

      .title {
        font-weight: 600;
        margin-right: auto;
      }

      nav.recent-runs {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        padding: 6px 14px;
        background: var(--vscode-sideBar-background);
        border-bottom: 1px solid var(--escurel-border);
      }

      .recent-label {
        font-size: 0.85em;
        color: var(--escurel-muted);
      }

      input.run-input {
        min-width: 240px;
        font-family: var(--vscode-editor-font-family);
        padding: 4px 8px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border);
        background: var(--vscode-input-background);
        color: var(--vscode-input-foreground);
      }

      button {
        font: inherit;
        padding: 4px 10px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground);
        cursor: pointer;
      }

      button.primary {
        background: var(--vscode-button-background);
        color: var(--vscode-button-foreground);
        border-color: transparent;
      }

      button[aria-pressed='true'] {
        border-color: var(--vscode-focusBorder);
        color: var(--vscode-textLink-foreground);
        font-weight: 600;
      }

      main.runs-body {
        flex: 1;
        min-height: 0;
        overflow: auto;
        padding: 12px 20px;
        display: flex;
        flex-direction: column;
      }

      .runs-detail-measure {
        width: 100%;
        max-width: 980px;
        margin-inline: auto;
        box-sizing: border-box;
        display: flex;
        flex-direction: column;
      }

      .runs-detail-measure escurel-run-detail {
        padding: 12px 0 40px;
      }

      escurel-thread-canvas {
        flex: 1;
        min-height: 360px;
      }

      .error-box {
        padding: 8px 10px;
        border: 1px solid var(--vscode-errorForeground);
        color: var(--vscode-errorForeground);
        border-radius: 6px;
        margin-bottom: 10px;
      }

      .runner-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        padding: 7px 14px;
        background: var(--vscode-editor-background);
        border-bottom: 1px solid var(--escurel-border);
        font-size: 0.88em;
      }

      .runner-bar .spacer {
        margin-right: auto;
      }

      .toolbar-segmented {
        display: inline-flex;
        border: 1px solid var(--escurel-border);
        border-radius: 6px;
        overflow: hidden;
      }

      .toolbar-segmented button {
        border: none;
        border-radius: 0;
        padding: 4px 10px;
        background: transparent;
        color: var(--escurel-muted);
      }

      .toolbar-segmented button + button {
        border-left: 1px solid var(--escurel-border);
      }

      .toolbar-segmented button[aria-pressed='true'] {
        background: var(--vscode-editor-background);
        color: var(--vscode-foreground);
        font-weight: 600;
      }

      .subtab-count {
        margin-left: 5px;
        font-size: 0.85em;
        color: var(--escurel-muted);
        font-variant-numeric: tabular-nums;
      }

      .run-log-strip {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px 12px;
        padding: 9px 12px;
        margin-bottom: 10px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-sideBar-background);
        font-size: 0.9em;
      }

      .run-log-strip-info {
        display: flex;
        flex-wrap: wrap;
        align-items: baseline;
        gap: 6px 10px;
        margin-right: auto;
      }

      .run-log-strip-title {
        font-weight: 600;
      }

      .run-log-strip-meta {
        color: var(--escurel-muted);
        font-size: 0.92em;
        font-variant-numeric: tabular-nums;
      }

      .run-log-strip-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
      }

      .log-pane-header {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px 12px;
        padding: 10px 14px;
        margin-bottom: 12px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-sideBar-background);
      }

      .log-pane-heading {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        margin-right: auto;
      }

      .log-pane-heading h2 {
        margin: 0;
        font-size: 1.05em;
        font-weight: 600;
      }

      .log-pane-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
      }

      details.runner-info {
        position: relative;
      }

      details.runner-info > summary {
        list-style: none;
        cursor: pointer;
      }

      details.runner-info > summary::-webkit-details-marker {
        display: none;
      }

      .runner-popover {
        position: absolute;
        top: calc(100% + 6px);
        left: 0;
        z-index: 30;
        min-width: 280px;
        max-width: 360px;
        padding: 10px 12px;
        border-radius: 8px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-editor-background);
        box-shadow: 0 8px 24px rgba(15, 23, 42, 0.14);
        display: flex;
        flex-direction: column;
        gap: 10px;
      }

      .runner-popover-entry {
        display: flex;
        flex-direction: column;
        gap: 4px;
        padding-top: 8px;
        border-top: 1px solid var(--escurel-border);
      }

      .runner-popover-entry:first-child {
        padding-top: 0;
        border-top: none;
      }

      .runner-popover-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
      }

      .runner-popover-name {
        font-weight: 600;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }

      .runner-popover-slots {
        font-size: 0.85em;
        color: var(--escurel-muted);
        font-variant-numeric: tabular-nums;
        white-space: nowrap;
      }

      .runner-popover-defaults {
        font-size: 0.85em;
        color: var(--escurel-muted);
      }

      .runner-popover-harnesses {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
      }

      .runner-tag {
        display: inline-flex;
        align-items: center;
        padding: 1px 6px;
        border-radius: 999px;
        font-size: 0.78em;
        border: 1px solid var(--escurel-border);
        color: var(--escurel-muted);
        background: var(--vscode-sideBar-background);
      }

      .runner-tag.exclusive {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground));
        border-color: color-mix(in srgb, currentColor 35%, transparent);
        background: color-mix(in srgb, currentColor 10%, transparent);
        font-weight: 600;
      }

      .run-list-empty {
        padding: 6px 4px;
        font-size: 0.86em;
      }

      .runs-layout {
        flex: 1;
        min-height: 0;
        display: grid;
        grid-template-columns: 270px minmax(0, 1fr);
      }

      .runs-sidebar {
        border-right: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background);
        padding: 10px;
        display: flex;
        flex-direction: column;
        gap: 8px;
        overflow: auto;
        min-width: 0;
      }

      .runs-sidebar .run-input {
        width: 100%;
        min-width: 0;
        box-sizing: border-box;
        font-family: var(--vscode-font-family);
      }

      .run-list {
        display: flex;
        flex-direction: column;
        gap: 4px;
      }

      .run-list-item {
        width: 100%;
        text-align: left;
        display: flex;
        flex-direction: column;
        gap: 2px;
        padding: 7px 9px;
        border-radius: 6px;
        border: 1px solid transparent;
        background: transparent;
      }

      .run-list-item:hover {
        background: var(--vscode-list-hoverBackground, #F1F5F9);
      }

      .run-list-item[aria-pressed='true'] {
        background: var(--vscode-editor-inactiveSelectionBackground, #E2E8F0);
        border-color: var(--escurel-border);
        color: var(--vscode-foreground);
      }

      .run-list-item-top {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 6px;
        width: 100%;
      }

      .run-list-title {
        font-weight: 600;
        font-size: 0.9em;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }

      .run-list-meta {
        font-size: 0.78em;
        color: var(--escurel-muted);
      }

      .lineage-strip {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        padding: 8px 12px;
        margin-bottom: 10px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-sideBar-background);
        font-size: 0.86em;
      }

      .lineage-strip-label {
        font-weight: 600;
        color: var(--escurel-muted);
        margin-right: 4px;
      }

      .lineage-node {
        display: inline-flex;
        align-items: center;
        gap: 5px;
        padding: 2px 8px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-editor-background);
        color: inherit;
        font: inherit;
        font-size: 0.94em;
        cursor: pointer;
      }

      .lineage-node:hover {
        border-color: var(--vscode-focusBorder);
      }

      .lineage-node strong {
        font-weight: 600;
      }

      .lineage-node.done,
      .lineage-node.processed,
      .lineage-node.approved,
      .lineage-node.promoted {
        border-color: color-mix(in srgb, var(--vscode-charts-green) 45%, transparent);
      }

      .lineage-node.failed,
      .lineage-node.dead_letter {
        border-color: color-mix(in srgb, var(--vscode-errorForeground) 45%, transparent);
      }

      .thread-pane {
        flex: 1;
        min-height: 0;
        display: flex;
        flex-direction: column;
      }

      .thread-action-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        padding: 8px 12px;
        margin-top: 8px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-sideBar-background);
        font-size: 0.88em;
      }

      .thread-action-bar .spacer {
        margin-right: auto;
      }

      .thread-action-kind {
        text-transform: uppercase;
        letter-spacing: 0.05em;
        font-size: 0.78em;
        font-weight: 600;
        color: var(--escurel-muted);
      }

      @container (max-width: 760px) {
        .runs-layout {
          grid-template-columns: 1fr;
        }
        .runs-sidebar {
          border-right: none;
          border-bottom: 1px solid var(--escurel-border);
          max-height: 180px;
        }
      }

      .badge {
        display: inline-flex;
        align-items: center;
        padding: 2px 8px;
        border-radius: 999px;
        font-size: 0.84em;
        font-weight: 600;
        border: 1px solid var(--escurel-border);
      }

      .badge.ok,
      .badge.warn,
      .badge.bad,
      .badge.accent {
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }

      .badge.ok {
        color: var(--vscode-charts-green);
      }
      .badge.warn {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground));
      }
      .badge.bad {
        color: var(--vscode-errorForeground);
      }
      .badge.accent {
        color: var(--vscode-textLink-foreground);
      }

      .control-banner {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        padding: 8px 10px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        margin-bottom: 10px;
        font-size: 0.9em;
      }

      .control-banner.ok {
        color: var(--vscode-charts-green);
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }

      .control-banner.warn {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground));
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }

      .control-banner.error {
        color: var(--vscode-errorForeground);
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }

      .link-btn {
        background: none;
        border: none;
        padding: 0;
        color: var(--vscode-textLink-foreground);
        text-decoration: underline;
      }

      .empty-state {
        padding: 28px 16px;
        text-align: center;
        color: var(--escurel-muted);
        border: 1px dashed var(--escurel-border);
        border-radius: 8px;
        margin: 12px 0;
      }

      .muted {
        color: var(--escurel-muted);
      }

      @container (max-width: 720px) {
        header.runs-header {
          padding: 8px 10px;
        }
      }
    `]}disconnectedCallback(){this.stopLivePolling(),super.disconnectedCallback()}stopLivePolling(){this.livePollTimer!==void 0&&(clearInterval(this.livePollTimer),this.livePollTimer=void 0),this.livePollStartedAt=0}shouldPollLive(){let e=this.lineage?.nodes??[];return this.runView?.status==="running"||e.some(i=>i.type==="run"&&i.state==="running")?!0:!!(this.approvedPlanInfo&&(!this.approvedPlanInfo.executingRunId||e.some(i=>i.id===this.approvedPlanInfo?.executingRunId&&i.state==="running")))}ensureLivePolling(e){if(!e||this.pushActive){this.stopLivePolling();return}this.livePollTimer===void 0&&(this.livePollStartedAt=Date.now(),this.livePollTimer=setInterval(()=>{if(this.pushActive||Date.now()-this.livePollStartedAt>12e4){this.stopLivePolling();return}this.refreshLive()},2500))}async fetchFullLineage(e){if(!this.transport?.listLineage)return{root_event_id:e,nodes:[]};let t=new Map,i;for(let s=0;s<20;s+=1){let a=await this.transport.listLineage({root_event_id:e,...i?{cursor:i}:{}}).catch(()=>null);if(!a)break;for(let d of a.nodes??[]){let l=t.get(d.id);if(!l)t.set(d.id,{...d});else{let p=Object.fromEntries(Object.entries(d).filter(([,h])=>h!=null));t.set(d.id,{...l,...p})}}if(!a.next_cursor||a.next_cursor===i)break;i=a.next_cursor}return{root_event_id:e,nodes:[...t.values()]}}emitCountsChangedIfSettled(e){let t=e.map(i=>`${i.id}:${i.state??""}`).sort().join("|");this.lastLiveSignature&&t!==this.lastLiveSignature&&this.dispatchEvent(new CustomEvent("escurel-counts-changed",{detail:{},bubbles:!0,composed:!0})),this.lastLiveSignature=t}willUpdate(e){e.has("initialRunId")&&this.initialRunId&&this.runIdInput!==this.initialRunId&&(this.runIdInput=this.initialRunId)}updated(e){e.has("pushActive")&&(this.pushActive?this.stopLivePolling():this.ensureLivePolling(this.shouldPollLive())),this.transport&&(e.has("transport")||e.has("initialRunId"))&&(this.initialRunId?queueMicrotask(()=>void this.loadRun(this.initialRunId)):e.has("transport")&&queueMicrotask(()=>void this.discoverRuns()))}notifyPushEvent(e){if(this.transport){if(this.loading||this.refreshing){this.pendingPushRefresh=!0;return}this.refreshLive()}}reportError(e){this.error=e}async fetchRecentEvents(){let e={events:[],has_more:!1},t=this.transport?.listEvents?await this.transport.listEvents({label_skill:"escurel:run",newest_first:!0,limit:25}).catch(()=>e):e;return t.events?.length||!this.transport?.listInbox?t.events??[]:(await this.transport.listInbox({limit:25}).catch(()=>e)).events??[]}async refreshLive(){if(!this.transport||this.loading||this.refreshing)return;let e=this.runView?.runId;if(!e){this.recentRuns.length===0&&!this.runIdInput.trim()&&await this.discoverRuns();return}this.refreshing=!0;try{let t=await this.fetchRecentEvents();t.length&&(this.recentRuns=Ye(t)),await this.loadRun(e,{inPlace:!0})}finally{this.refreshing=!1,this.pendingPushRefresh&&(this.pendingPushRefresh=!1,queueMicrotask(()=>void this.refreshLive()))}}async discoverRuns(){if(this.transport){this.loading=!0,this.error=void 0;try{let[e,t]=await Promise.all([this.transport.listRuntimes?this.transport.listRuntimes().catch(()=>({runtimes:[]})):Promise.resolve({runtimes:[]}),this.transport.listSkills().catch(()=>[])]);this.runtimes=e.runtimes??[],this.skills=t,this.recentRuns=Ye(await this.fetchRecentEvents()),this.discovered=!0;let i=this.recentRuns[0]?.runId;i?(this.runIdInput=i,await this.loadRun(i)):(this.runView=void 0,this.threadView=void 0,this.threadLayout=void 0,this.threadFocus=void 0,this.transcript=void 0,this.cachedTranscript=void 0)}catch(e){this.error=e instanceof Error?e.message:String(e),this.discovered=!0}finally{this.loading=!1,this.pendingPushRefresh&&!this.refreshing&&(this.pendingPushRefresh=!1,queueMicrotask(()=>void this.refreshLive()))}}}async fetchTranscriptState(e,t){if(!this.transport?.fetchRunTranscript)return{status:"absent",message:"Transcripts are not exposed by this server."};let i=t?.trim().toLowerCase()==="running";try{let s=await this.transport.fetchRunTranscript(e);if(s?.blob?.bytes_base64){let a=us(s.blob.bytes_base64);return{status:"ready",records:gs(a),raw:a,...typeof s.blob.size=="number"?{bytes:s.blob.size}:{}}}return i?{status:"pending",message:"The transcript is stored when the run finishes."}:{status:"absent",message:"No transcript stored for this run."}}catch(s){let a=Z(s),d=(s instanceof Ke?s.code:void 0)??a;return d.includes("transcript_absent")?i?{status:"pending",message:"The transcript is stored when the run finishes."}:{status:"absent",message:"No transcript stored for this run."}:d.includes("transcript_expired")?{status:"expired",message:"This run transcript is past its retention window."}:d.includes("run_not_found")?i?{status:"pending",message:"The transcript is stored when the run finishes."}:{status:"not-found",message:"Transcript unavailable for this run."}:{status:"error",message:a}}}async retryTranscript(){let e=this.runView?.runId||this.runIdInput.trim();if(!e)return;let t=this.loadGeneration;this.cachedTranscript=void 0,this.transcript={status:"loading"};let i=await this.fetchTranscriptState(e,this.runView?.status);t===this.loadGeneration&&(this.cachedTranscript=i,this.transcript=i)}async loadRun(e,t={}){let i=e.trim();if(!this.transport||!i)return;let s=t.inPlace===!0,a=s?this.loadGeneration:++this.loadGeneration;s||(this.loading=!0,this.error=void 0,this.runIdInput=i,this.cachedTranscript=void 0,this.runView=void 0,this.threadView=void 0,this.threadLayout=void 0,this.threadFocus=void 0,this.transcript=void 0,this.rootEventId=void 0,this.runPageId=void 0,this.lineage=void 0,this.collapsed=new Set,this.steerReplyState=void 0,this.selectedThreadNodeId="",this.approvedPlanInfo=void 0);try{let[d,l]=await Promise.all([this.transport.listEvents?.({run_id:i})??Promise.resolve({events:[],has_more:!1}),this.transport.listRuntimes?this.transport.listRuntimes().catch(()=>({runtimes:this.runtimes})):Promise.resolve({runtimes:this.runtimes})]);if(a!==this.loadGeneration)return;this.runtimes=l.runtimes??this.runtimes;let p=d.events.find(O=>O.root_event_id)?.root_event_id??d.events[0]?.event_id;this.rootEventId=p;let h=d.events.find(O=>O.title==="run-started")??d.events[0];this.runPageId=h?.instance_page_id??d.events.find(O=>O.instance_page_id)?.instance_page_id??void 0;let u=p?await this.fetchFullLineage(p):{root_event_id:i,nodes:[]};if(a!==this.loadGeneration)return;let v=this.transport.getRunToolCalls?await this.transport.getRunToolCalls({run_id:i,limit:100}).catch(()=>({run_id:i,calls:[],next_after:null})):{run_id:i,calls:[],next_after:null};if(a!==this.loadGeneration)return;let f=ml(i,d.events,u.nodes??[],this.runtimes),x=s?this.runView:void 0,y=nn(x?{...f,calls:x.calls,nextAfter:x.nextAfter}:f,v);this.runView=y;let w=u.nodes??[];this.approvedPlanInfo=Rn(w).get(i),this.lineage=p&&w.length?{rootEventId:p,nodes:w}:void 0,this.layoutThread(),this.emitCountsChangedIfSettled(w),y.status==="running"||w.some(O=>O.type==="run"&&O.state==="running")?this.ensureLivePolling(!0):this.approvedPlanInfo&&(!this.approvedPlanInfo.executingRunId||w.some(O=>O.id===this.approvedPlanInfo?.executingRunId&&O.state==="running"))?this.ensureLivePolling(!0):s&&this.ensureLivePolling(!1);let _=rn(d.events,i),T=_!=="Run"?_:y.skill??_,E=this.approvedPlanInfo&&y.status.trim().toLowerCase()==="planned"?"approved":ye(y.status);if(this.recentRuns=this.recentRuns.map(O=>O.runId===i?{...O,title:T,status:E}:O),s&&this.cachedTranscript?.status==="ready"&&y.status!=="running")return;let z=await this.fetchTranscriptState(i,y.status);if(a!==this.loadGeneration)return;this.cachedTranscript=z,this.transcript=z,this.discovered=!0}catch(d){if(a!==this.loadGeneration||s)return;this.error=Z(d)}finally{a===this.loadGeneration&&(this.loading=!1,!s&&this.pendingPushRefresh&&!this.refreshing&&(this.pendingPushRefresh=!1,queueMicrotask(()=>void this.refreshLive())))}}layoutThread(){let e=this.lineage?xl(this.lineage.rootEventId,this.lineage.nodes,this.collapsed):void 0;this.threadView=e?.view,this.threadLayout=e?.layout,this.threadFocus=e?.focus}askHost(e,t,i){this.dispatchEvent(new CustomEvent(e,{detail:t,bubbles:!0,composed:!0,cancelable:!0}))&&(this.controlBanner={tone:"warn",text:`This view cannot open it here. ${i}`})}openPage(e){e&&this.askHost("escurel-open-page",{pageId:e},`Page: ${e}`)}openDraft(e){this.askHost("escurel-review-draft",{draftId:e},`Draft: ${e}`)}viewSkill(e){e&&this.askHost("escurel-view-skill",{skill:e},`Skill: ${e}`)}openRunnerLog(e){let t=(e??this.runView?.runId??this.runIdInput).trim();t&&this.askHost("escurel-open-runner-log",{runId:t},`Local runner.log for run ${t}`)}async loadMoreCalls(e){let t=this.runView;if(!t||!this.transport?.getRunToolCalls)return;let i=this.loadGeneration;try{let s=await this.transport.getRunToolCalls({run_id:t.runId,limit:100,after:e});i===this.loadGeneration&&this.runView&&(this.runView=nn(this.runView,s))}catch(s){if(i!==this.loadGeneration||!this.runView)return;this.controlBanner={tone:"error",text:`Could not load more steps: ${Z(s)}`},this.runView={...this.runView}}}async handleThreadMessage(e){let t="nodeId"in e?this.threadView?.nodes.find(i=>i.id===e.nodeId):void 0;switch(e.type){case"toggle-collapse":this.collapsed.delete(e.nodeId)||this.collapsed.add(e.nodeId),this.layoutThread();return;case"expand-all":this.collapsed.clear(),this.layoutThread();return;case"open-node":if(!t)return;t.target.open==="run"?await this.showRun(t.target.runId):t.target.open==="page"&&t.target.pageId?this.openPage(t.target.pageId):t.target.open==="review"&&t.target.draftId?this.openDraft(t.target.draftId):this.openPage(t.pageId);return;case"select-node":this.selectedThreadNodeId=e.nodeId;return;case"open-link":e.link==="skill"?this.viewSkill(t?.skill):e.link==="page"?this.openPage(t?.pageId):e.link==="run"&&t?.runId?await this.showRun(t.runId):e.link==="review"&&t?.kind==="draft"&&this.openDraft(t.id);return;case"view-skill":this.viewSkill(e.skill);return;case"open-wikilink":this.askHost("escurel-wikilink",{wikilink:e.wikilink},`Link: ${e.wikilink}`);return;case"start-skill":this.triggerOpen=!0;return;case"promote":case"discard":e.draftId&&this.openDraft(e.draftId);return;case"run-control":e.runId&&await this.handleRunMessage({type:"run-control",action:e.action,runId:e.runId});return;case"refresh":await this.refreshLive();return;case"ready":return;default:}}async showRun(e){this.subTab="detail",this.runView?.runId!==e&&await this.loadRun(e)}async dispatchControl(e){return this.transport?this.transport.sendRunControl?this.transport.sendRunControl(e):er(this.transport,e):{kind:"refused",message:"No transport connected."}}async runTenantControl(e){if(!this.runnerActionPending){this.runnerActionPending=!0,this.controlBanner=void 0;try{let t=await this.dispatchControl({action:e});t.kind==="refused"?this.controlBanner={tone:"error",text:t.message}:t.kind==="result"?(this.runnerPaused=e==="pause",this.controlBanner={tone:"ok",text:St(t.result)}):t.kind==="timeout"&&(this.runnerPaused=e==="pause",this.controlBanner={tone:"warn",text:t.lookupFailed?"Control sent, but the answer could not be read.":"Control sent. Waiting for runner to act."})}finally{this.runnerActionPending=!1}}}async handleRunMessage(e){if(!(!e||typeof e!="object"))switch(e.type){case"load-transcript":{if(this.cachedTranscript?.status==="ready")this.transcript={...this.cachedTranscript};else if(this.runIdInput.trim()){let t=await this.fetchTranscriptState(this.runIdInput.trim(),this.runView?.status);this.cachedTranscript=t,this.transcript=t}else this.transcript={status:"absent",message:"No run selected."};return}case"open-thread":this.subTab="thread";return;case"open-page":this.openPage(e.pageId);return;case"open-produced":this.openPage(this.runView?.producedPageId);return;case"open-output":{let t=this.runView?.calls.find(i=>i.seq===e.seq)?.output;t?.draftId?this.openDraft(t.draftId):this.openPage(t?.branch?t.basePageId:t?.pageId);return}case"view-skill":this.viewSkill(e.skill);return;case"propose-skill-improvement":{let t=this.runView?.skill;t&&this.askHost("escurel-propose-skill-improvement",{skill:t,runId:this.runView.runId},`Skill: ${t}`);return}case"load-more-calls":await this.loadMoreCalls(e.after);return;case"ready":return;case"refresh":this.runIdInput.trim()?await this.loadRun(this.runIdInput.trim()):await this.discoverRuns();return;case"copy-run-id":this.runIdInput&&await navigator.clipboard?.writeText(this.runIdInput).catch(()=>{});return;case"copy-trace-id":await navigator.clipboard?.writeText(e.traceId).catch(()=>{});return;case"steer":{let t=this.runView?.runId??this.runIdInput.trim();if(!t)return;let i=await this.dispatchControl({action:"inject",runId:t,text:e.text}),s=ui(i);this.steerReplyState=s,this.controlBanner={tone:s.sent?"ok":"error",text:s.message};return}case"run-control":{let t=e.runId||this.runView?.runId||this.runIdInput.trim();if(e.action==="approve"){if(this.approving)return;if(!this.transport?.captureEvent){this.controlBanner={tone:"error",text:"This transport does not support approving plans."};return}let a=this.runView?.skill;if(!a||a.startsWith("escurel:")){this.controlBanner={tone:"error",text:"Cannot approve plan: skill name is unavailable for this run."};return}if(!t){this.controlBanner={tone:"error",text:"Cannot approve plan: run id is unavailable."};return}this.approving=!0;try{let d=this.lineage?.nodes.find(_=>_.id===this.rootEventId),l=this.lineage?.nodes.find(_=>_.id===t),p=(typeof l?.parent=="string"&&l.parent.trim()?l.parent.trim():void 0)??this.rootEventId,h=typeof d?.title=="string"&&d.title.trim()?d.title.trim():"",u="",v;if(p&&this.transport.listEvents){let T=(await this.transport.listEvents({event_id:p}).catch(()=>({events:[],has_more:!1}))).events[0];T&&(T.title?.trim()&&(h=T.title.trim()),T.body?.trim()&&(u=T.body.trim()),T.instance_page_id?.trim()&&(v=T.instance_page_id.trim()))}let f=this.runView?.targetPageId||this.runPageId||v||(typeof d?.instance_page_id=="string"?d.instance_page_id:void 0),x=h?h.startsWith("Approve:")?h:`Approve: ${h}`:void 0,y=pi({skill:a,...f?{pageId:f}:{},planRunId:t,...this.runView?.harness?{harness:this.runView.harness}:{},...x?{title:x}:{},...u?{body:u}:{}}),w=await this.transport.captureEvent(y);this.controlBanner={tone:"ok",text:`Plan approved; queued event ${w.event_id}.`,...w.run_id?{newRunId:w.run_id}:{}};let b=await this.fetchRecentEvents();b.length&&(this.recentRuns=Ye(b)),this.runIdInput.trim()&&await this.loadRun(this.runIdInput.trim(),{inPlace:!0}),this.ensureLivePolling(!0),this.dispatchEvent(new CustomEvent("escurel-run-triggered",{bubbles:!0,composed:!0,detail:{source:"runs-approve",eventId:w.event_id,runId:w.run_id}})),this.dispatchEvent(new CustomEvent("escurel-counts-changed",{detail:{},bubbles:!0,composed:!0}))}catch(d){this.controlBanner={tone:"error",text:d instanceof Error?d.message:String(d)}}finally{this.approving=!1}return}let i;if(e.action==="cancel"&&t)i={action:"cancel",runId:t};else if(e.action==="retry"&&t)i={action:"retry",runId:t};else if(e.action==="requeue"){let a=this.rootEventId;if(!a){this.controlBanner={tone:"error",text:"Cannot requeue: root event ID is unavailable for this run."};return}i={action:"requeue",eventId:a}}if(!i)return;let s=await this.dispatchControl(i);s.kind==="refused"?this.controlBanner={tone:"error",text:s.message}:s.kind==="result"?(this.controlBanner={tone:s.result.outcome==="refused"?"error":"ok",text:St(s.result),...s.result.newRunId?{newRunId:s.result.newRunId}:{}},s.result.outcome!=="refused"&&(i.action==="retry"||i.action==="requeue")&&this.dispatchEvent(new CustomEvent("escurel-run-triggered",{bubbles:!0,composed:!0,detail:{source:`runs-${i.action}`,runId:s.result.newRunId}})),this.runIdInput.trim()&&await this.loadRun(this.runIdInput.trim())):s.kind==="timeout"&&(this.controlBanner={tone:"warn",text:s.lookupFailed?"Request sent, but the answer could not be read.":"Request sent. The runner acts on it as it polls."});return}default:}}renderThreadSelectionBar(){let e=this.threadView?.nodes.find(i=>i.id===this.selectedThreadNodeId);if(!e)return c;let t=e.chips[0]?zt(e.chips[0].text).text:"";return o`<div class="thread-action-bar" role="region" aria-label="Selected node actions">
      <span class="thread-action-kind">${e.subtitle||e.kind}</span>
      <strong>${e.title}</strong>
      ${t?o`<span class="badge">${t}</span>`:c}
      <span class="spacer"></span>
      ${e.target.open==="run"?o`<button
            type="button"
            class="primary"
            @click=${()=>void this.showRun(e.target.open==="run"?e.target.runId:e.id)}
          >
            Open Run
          </button>`:c}
      ${e.pageId?o`<button
            type="button"
            class=${e.target.open==="page"?"primary":""}
            @click=${()=>this.openPage(e.pageId)}
          >
            Open Document
          </button>`:c}
      ${e.target.open==="review"&&e.target.draftId?o`<button
            type="button"
            class="primary"
            @click=${()=>e.target.open==="review"&&e.target.draftId?this.openDraft(e.target.draftId):void 0}
          >
            Review Draft
          </button>`:c}
      ${e.needsYou?.reason==="approve-plan"?o`<button
            type="button"
            class="primary"
            @click=${()=>void this.handleRunMessage({type:"run-control",action:"approve",runId:e.id})}
          >
            Approve Plan
          </button>`:c}
      ${e.skill?o`<button type="button" @click=${()=>this.viewSkill(e.skill)}>View Skill</button>`:c}
    </div>`}transcriptMetaSummary(){let e=this.transcript?.status==="ready"?this.transcript:void 0,t=this.runView?.transcript,i=e?e.records.length:t?.records,s=e?.bytes??t?.bytes;if(i!==void 0&&i>0){let a=[`${i} ${i===1?"record":"records"}`];return s!==void 0&&s>0&&a.push(ps(s)),{count:i,text:a.join(" \xB7 ")}}return!this.transcript||this.transcript.status==="loading"?{text:"Loading transcript\u2026"}:this.transcript.status==="pending"?{text:"Stored when run finishes"}:this.transcript.status==="ready"?{count:0,text:"0 records"}:{text:"No stored transcript"}}renderRunLogStrip(){let e=this.runView;if(!e)return c;let t=this.transcriptMetaSummary();return o`<div class="run-log-strip" role="region" aria-label="Run log and transcript">
      <div class="run-log-strip-info">
        <span class="run-log-strip-title">Log &amp; Transcript</span>
        <span class="run-log-strip-meta">${t.text}</span>
      </div>
      <div class="run-log-strip-actions">
        <button
          type="button"
          data-action="open-transcript"
          @click=${()=>{this.subTab="log"}}
        >
          View Log &amp; Transcript
        </button>
        <button
          type="button"
          data-action="open-runner-log"
          @click=${()=>this.openRunnerLog(e.runId)}
        >
          Open local runner.log
        </button>
      </div>
    </div>`}renderLogPane(){let e=this.runView;if(!e)return c;let t=this.transcriptMetaSummary(),i=e.status==="failed"||e.status==="dead_letter"?"bad":e.status==="processed"||e.status==="planned"?"ok":"accent";return o`<div class="runs-detail-measure">
      <div class="log-pane-header">
        <div class="log-pane-heading">
          <h2>${Tr(e).title}</h2>
          <span class=${`badge ${i}`}>${ye(e.status)}</span>
          <span class="run-log-strip-meta">${t.text}</span>
        </div>
        <div class="log-pane-actions">
          <button
            type="button"
            data-action="refresh-transcript"
            @click=${()=>void this.retryTranscript()}
          >
            Refresh
          </button>
          <button
            type="button"
            data-action="open-runner-log"
            @click=${()=>this.openRunnerLog(e.runId)}
          >
            Open local runner.log
          </button>
        </div>
      </div>
      <escurel-run-transcript
        .state=${this.transcript}
        .runId=${e.runId}
        .showLocalLogAction=${!0}
        @escurel-transcript-retry=${()=>void this.retryTranscript()}
        @escurel-open-runner-log=${s=>{s.stopPropagation(),this.openRunnerLog(s.detail?.runId??e.runId)}}
      ></escurel-run-transcript>
    </div>`}renderInlineLineageStrip(){let e=this.threadView?.nodes??[];if(!e.length)return c;let t=e.length>5,i=t?[e[0],...e.filter(s=>s.id===this.runView?.runId&&s.id!==e[0].id&&s.id!==e.at(-1).id),e.at(-1)]:e;return o`<div class="lineage-strip" aria-label="Lineage">
      <span class="lineage-strip-label">Lineage:</span>
      ${i.map((s,a)=>o`
          ${a>0?o`<span class="muted" aria-hidden="true">→</span>`:c}
          <button
            type="button"
            class=${`lineage-node ${s.state??""}`}
            @click=${()=>void this.handleThreadMessage({type:"open-node",nodeId:s.id})}
          >
            <strong>${s.title}</strong>
            ${s.chips[0]?o`<span class="muted">${zt(s.chips[0].text).text}</span>`:c}
          </button>
        `)}
      ${t?o`<button
            type="button"
            class="link-btn"
            @click=${()=>{this.subTab="thread"}}
          >
            View full graph (${e.length} nodes) →
          </button>`:c}
    </div>`}render(){let e=!this.loading&&!this.runView&&this.discovered,t=!!(this.threadView&&this.threadLayout&&this.threadFocus),i=st(this.runtimes),s=i.onlineCount>0,a=this.runFilter.trim().toLowerCase(),d=a?this.recentRuns.filter(h=>h.title.toLowerCase().includes(a)||h.runId.toLowerCase().includes(a)||h.status.toLowerCase().includes(a)):this.recentRuns,l=this.loading||this.runnerActionPending||this.approving,p=this.approving?"Approving plan\u2026":this.runnerActionPending?this.runnerPaused?"Resuming runner\u2026":"Pausing runner\u2026":`Loading run ${this.runIdInput||""}\u2026`.trim();return o`
      ${l?o`<div class="escurel-progress-bar" role="progressbar" aria-label=${p}></div>`:c}
      ${this.hideHeader?c:o`<header class="runs-header">
            <span class="title">Runs &amp; Harnesses</span>
            <button
              type="button"
              @click=${()=>void(this.runIdInput.trim()?this.loadRun(this.runIdInput):this.discoverRuns())}
            >
              Refresh
            </button>
          </header>`}
      <section class="runner-bar" aria-label="Runner toolbar">
        <details class="runner-info">
          <summary class=${`badge ${s?"ok":"warn"}`}>
            ${s?`${i.onlineCount} runner${i.onlineCount===1?"":"s"} online (${i.liveRuns}/${i.maxConcurrent||"\u221E"}) \u25BE`:"No runner online \u25BE"}
          </summary>
          <div class="runner-popover">
            ${i.onlineRunners.length?i.onlineRunners.map(h=>{let u=Tt(h),v=h.default_harness??h.harnesses.find(b=>b.available!==!1)?.name,f=v?h.harnesses.find(b=>b.name===v)?.default_model:void 0,x=[v,f,h.default_thinking].map(b=>b?.trim()).filter(Boolean).join(" \xB7 "),y=di(h.labels),w=(h.harnesses??[]).filter(b=>b.available!==!1);return o`<div class="runner-popover-entry">
                    <div class="runner-popover-head">
                      <span class="runner-popover-name" title=${h.runner_id}>${u}</span>
                      <span class="runner-popover-slots"
                        >${h.live_runs}/${h.max_concurrent||"\u221E"}</span
                      >
                    </div>
                    ${x?o`<div class="runner-popover-defaults">${x}</div>`:c}
                    <div class="runner-popover-harnesses">
                      ${h.exclusive?o`<span class="runner-tag exclusive">exclusive</span>`:c}
                      ${w.map(b=>o`<span class="badge accent">${b.name}</span>`)}
                      ${y.map(b=>o`<span class="runner-tag">${b}</span>`)}
                    </div>
                  </div>`}):o`<span class="muted">No active local or external runner connected.</span>`}
          </div>
        </details>
        ${s?o`<button
              type="button"
              data-action=${this.runnerPaused?"resume-runner":"pause-runner"}
              ?disabled=${this.runnerActionPending}
              @click=${()=>void this.runTenantControl(this.runnerPaused?"resume":"pause")}
            >
              ${this.runnerActionPending?o`<span class="escurel-spinner" aria-hidden="true"></span>${this.runnerPaused?"Resuming\u2026":"Pausing\u2026"}`:this.runnerPaused?"Resume Runner":"Pause Runner"}
            </button>`:o`<button
              type="button"
              data-action="start-runner"
              @click=${()=>this.dispatchEvent(new CustomEvent("escurel-start-runner",{bubbles:!0,composed:!0}))}
            >
              Start Local Runner
            </button>`}
        <span class="spacer"></span>
        <div class="toolbar-segmented" role="group" aria-label="Run view mode">
          <button
            type="button"
            data-subtab="detail"
            aria-pressed=${this.subTab==="detail"?"true":"false"}
            @click=${()=>{this.subTab="detail"}}
          >
            Detail
          </button>
          <button
            type="button"
            data-subtab="log"
            aria-pressed=${this.subTab==="log"?"true":"false"}
            @click=${()=>{this.subTab="log";let h=this.runIdInput.trim();h&&h!==this.runView?.runId&&!this.loading&&this.loadRun(h)}}
          >
            Log &amp; Transcript${(()=>{let h=this.transcriptMetaSummary().count;return h&&h>0?o`<span class="subtab-count">${h}</span>`:c})()}
          </button>
          <button
            type="button"
            data-subtab="thread"
            aria-pressed=${this.subTab==="thread"?"true":"false"}
            @click=${()=>{this.subTab="thread";let h=this.runIdInput.trim();h&&h!==this.runView?.runId&&!this.loading&&this.loadRun(h)}}
          >
            Thread Graph
          </button>
        </div>
        <button
          type="button"
          class="primary"
          data-action="trigger-run"
          @click=${()=>{this.triggerOpen=!0}}
        >
          + Run Skill
        </button>
      </section>
      <div class="runs-layout">
        <aside class="runs-sidebar" aria-label="Runs list">
          <input
            class="run-input"
            aria-label="Filter runs or paste Run ID"
            placeholder="Filter runs or paste ID…"
            .value=${this.runFilter}
            @input=${h=>{this.runFilter=h.target.value}}
            @keydown=${h=>{h.key==="Enter"&&this.runFilter.trim()&&this.loadRun(this.runFilter.trim())}}
          />
          <div class="run-list">
            ${d.map(h=>o`<button
                type="button"
                class="run-list-item"
                data-run-id=${h.runId}
                title=${h.runId}
                aria-pressed=${this.runIdInput===h.runId?"true":"false"}
                @click=${()=>void this.loadRun(h.runId)}
              >
                <span class="run-list-item-top">
                  <span class="run-list-title">${h.title}</span>
                  <span class="badge">${h.status}</span>
                </span>
                <span class="run-list-meta" title=${h.at?re(h.at):h.runId}>${h.at?De(h.at):h.shortId}</span>
              </button>`)}
            ${!d.length&&!this.loading?o`<span class="muted run-list-empty">
                  ${this.runFilter.trim()?"Press Enter to load this Run ID.":"No runs recorded yet."}
                </span>`:c}
          </div>
        </aside>
        <main class="runs-body">
          ${this.controlBanner||this.error||this.loading?o`<div class="runs-detail-measure">
                ${this.controlBanner?o`<div class=${`control-banner ${this.controlBanner.tone}`} role="status">
                      <span>${this.controlBanner.text}</span>
                      ${this.controlBanner.newRunId?o`<button
                            type="button"
                            class="link-btn"
                            @click=${()=>void this.loadRun(this.controlBanner.newRunId)}
                          >
                            Open ${this.controlBanner.newRunId} →
                          </button>`:c}
                      <button
                        type="button"
                        class="link-btn"
                        aria-label="Dismiss message"
                        @click=${()=>{this.controlBanner=void 0}}
                      >
                        ×
                      </button>
                    </div>`:c}
                ${this.error?o`<div class="error-box">${this.error}</div>`:c}
                ${this.loading?o`<div class="muted">Loading run ${this.runIdInput}…</div>`:c}
              </div>`:c}
          ${e?o`<div class="runs-detail-measure">
                <div class="empty-state" role="status">
                  No runs recorded yet. Click + Run Skill or paste a Run ID on the left.
                </div>
              </div>`:this.subTab==="detail"?this.runView?o`<div class="runs-detail-measure">
                    ${this.approvedPlanInfo&&this.runView.status.trim().toLowerCase()==="planned"?o`<div class="control-banner ok" role="status">
                          <span>This plan was approved.</span>
                          ${this.approvedPlanInfo.executingRunId?o`<button
                                type="button"
                                class="link-btn"
                                @click=${()=>void this.showRun(this.approvedPlanInfo.executingRunId)}
                              >
                                Open executing run →
                              </button>`:o`<button
                                type="button"
                                class="link-btn"
                                @click=${()=>{this.subTab="thread"}}
                              >
                                View thread graph →
                              </button>`}
                        </div>`:c}
                    ${this.renderInlineLineageStrip()}
                    ${this.renderRunLogStrip()}
                    <escurel-run-detail
                      .view=${this.runView}
                      .transcript=${this.transcript}
                      .steerReply=${this.steerReplyState}
                      .showLocalLogAction=${!0}
                      @escurel-message=${h=>void this.handleRunMessage(h.detail)}
                      @escurel-open-runner-log=${h=>{h.stopPropagation(),this.openRunnerLog(h.detail?.runId??this.runView?.runId)}}
                    ></escurel-run-detail>
                  </div>`:c:this.subTab==="log"?this.runView?this.renderLogPane():c:t?o`<div class="thread-pane">
                    <escurel-thread-canvas
                      .view=${this.threadView}
                      .layout=${this.threadLayout}
                      .focus=${this.threadFocus}
                      @escurel-message=${h=>void this.handleThreadMessage(h.detail)}
                    ></escurel-thread-canvas>
                    ${this.renderThreadSelectionBar()}
                  </div>`:o`<div class="runs-detail-measure">
                    <div class="empty-state" role="status">
                      No lineage graph available for this run yet.
                    </div>
                  </div>`}
        </main>
      </div>
      <escurel-trigger-dialog
        .open=${this.triggerOpen}
        .transport=${this.transport}
        .skill=${this.runView?.skill??this.skills[0]?.id??""}
        .skills=${this.skills}
        .runtimes=${this.runtimes}
        @escurel-close=${()=>{this.triggerOpen=!1}}
        @escurel-triggered=${h=>{this.controlBanner={tone:"ok",text:`Queued event ${h.detail.eventId}.`,...h.detail.runId?{newRunId:h.detail.runId}:{}},this.dispatchEvent(new CustomEvent("escurel-run-triggered",{bubbles:!0,composed:!0,detail:{source:"runs-dialog",eventId:h.detail.eventId,runId:h.detail.runId}}))}}
      ></escurel-trigger-dialog>
    `}};g([k({attribute:!1})],q.prototype,"transport",2),g([k({type:String})],q.prototype,"initialRunId",2),g([k({type:Boolean})],q.prototype,"hideHeader",2),g([k({type:Boolean})],q.prototype,"pushActive",2),g([m()],q.prototype,"recentRuns",2),g([m()],q.prototype,"runFilter",2),g([m()],q.prototype,"runnerPaused",2),g([m()],q.prototype,"runView",2),g([m()],q.prototype,"transcript",2),g([m()],q.prototype,"threadView",2),g([m()],q.prototype,"threadLayout",2),g([m()],q.prototype,"threadFocus",2),g([m()],q.prototype,"subTab",2),g([m()],q.prototype,"loading",2),g([m()],q.prototype,"discovered",2),g([m()],q.prototype,"error",2),g([m()],q.prototype,"runIdInput",2),g([m()],q.prototype,"rootEventId",2),g([m()],q.prototype,"runPageId",2),g([m()],q.prototype,"runtimes",2),g([m()],q.prototype,"skills",2),g([m()],q.prototype,"controlBanner",2),g([m()],q.prototype,"steerReplyState",2),g([m()],q.prototype,"triggerOpen",2),g([m()],q.prototype,"runnerActionPending",2),g([m()],q.prototype,"selectedThreadNodeId",2),g([m()],q.prototype,"approving",2),g([m()],q.prototype,"approvedPlanInfo",2);customElements.get("escurel-runs-panel")||customElements.define("escurel-runs-panel",q);function yl(n){return n.map((r,e)=>{let t=r.metadata??{},i=typeof t.run_id=="string"?t.run_id:void 0;return r.role==="assistant"?{kind:"assistant",key:r.msg_id??`row-${e}`,text:r.content,ts:r.ts,status:"ok",...i?{runId:i}:{},drafts:[]}:{kind:"user",key:r.msg_id??`row-${e}`,text:r.content,ts:r.ts}})}var Pe=class extends P{constructor(){super(...arguments);this.channel="#supply-chain";this.channels=["#supply-chain","#ops","#general"];this.messages=[];this.sending=!1;this.newChatCounter=1}static{this.styles=[B,M`
      :host {
        display: flex;
        flex-direction: column;
        height: 100%;
        min-height: 0;
        container-type: inline-size;
        background: var(--vscode-editor-background);
        color: var(--vscode-foreground);
        font-family: var(--vscode-font-family);
      }

      .error-box {
        margin: 8px 12px 0;
        padding: 6px 10px;
        border: 1px solid var(--vscode-errorForeground);
        color: var(--vscode-errorForeground);
        border-radius: 6px;
      }

      .chat-host {
        flex: 1;
        min-height: 0;
        display: flex;
        flex-direction: column;
      }

      escurel-chat {
        flex: 1;
        height: 100%;
        min-height: 0;
      }

      @container (max-width: 680px) {
        .error-box {
          margin: 6px 8px 0;
        }
      }
    `]}updated(e){(e.has("transport")||e.has("channel"))&&this.transport&&queueMicrotask(()=>void this.loadMessages())}async loadMessages(){if(this.transport?.listMessages){this.error=void 0;try{let e=await this.transport.listMessages({chat_group_id:this.channel,limit:100,direction:"asc"});this.messages=e.messages??[]}catch(e){this.error=e instanceof Error?e.message:String(e)}}}async sendMessage(e){let t=e.trim();if(!(!t||!this.transport?.appendMessage||this.sending)){this.sending=!0,this.error=void 0;try{await this.transport.appendMessage({chat_group_id:this.channel,role:"user",content:t}),await this.loadMessages()}catch(i){this.error=i instanceof Error?i.message:String(i)}finally{this.sending=!1}}}async handleChatMessage(e){if(!(!e||typeof e!="object"))switch(e.type){case"send":await this.sendMessage(e.text);return;case"open-conversation":this.channels.includes(e.key)&&(this.channel=e.key);return;case"new-chat":{let t=`#chat-${this.newChatCounter++}`;this.channels=[...this.channels,t],this.messages=[],this.channel=t;return}case"show-run":{let t=this.buildChatState().rows.find(i=>i.key===e.key);t?.kind==="assistant"&&t.runId&&this.dispatchEvent(new CustomEvent("escurel-open-run",{detail:{runId:t.runId},bubbles:!0,composed:!0}));return}case"open-wikilink":this.dispatchEvent(new CustomEvent("escurel-wikilink",{detail:e.wikilink,bubbles:!0,composed:!0}));return;case"review-draft":this.dispatchEvent(new CustomEvent("escurel-review-draft",{detail:{key:e.key,index:e.index},bubbles:!0,composed:!0}));return;default:return}}buildChatState(){return{status:"ready",recent:this.channels.map(e=>({key:e,title:e,when:""})),current:{key:this.channel,title:this.channel},rows:yl(this.messages),focus:[],canSend:!this.sending}}render(){return o`
      ${this.error?o`<div class="error-box">${this.error}</div>`:c}
      <div class="chat-host">
        <escurel-chat
          .state=${this.buildChatState()}
          @escurel-message=${e=>void this.handleChatMessage(e.detail)}
        ></escurel-chat>
      </div>
    `}};g([k({attribute:!1})],Pe.prototype,"transport",2),g([k({type:String})],Pe.prototype,"channel",2),g([k({type:Array})],Pe.prototype,"channels",2),g([m()],Pe.prototype,"messages",2),g([m()],Pe.prototype,"sending",2),g([m()],Pe.prototype,"error",2);customElements.get("escurel-chat-panel")||customElements.define("escurel-chat-panel",Pe);var kl=/^[A-Za-z0-9_-]+$/;function Tn(n){return JSON.stringify(n)}function wl(n){let r=n.trim();if(r.length>=2&&r.startsWith('"')&&r.endsWith('"'))try{let e=JSON.parse(r);if(typeof e=="string")return e}catch{return r.slice(1,-1).replace(/\\"/g,'"').replace(/\\\\/g,"\\")}return r.length>=2&&r.startsWith("'")&&r.endsWith("'")?r.slice(1,-1).replace(/''/g,"'"):r}function Zs(n){let r=String(n??"").replace(/^\uFEFF/,""),e=/^---\r?\n([\s\S]*?)\r?\n---(?:\r?\n|$)/.exec(r);if(!e)return[];let t=(e[1]??"").split(/\r?\n/),i=[];for(let s=0;s<t.length;s++){let a=t[s]??"";if(!a.trim()||/^\s/.test(a)||a.trimStart().startsWith("#"))continue;let d=/^([A-Za-z0-9_-]+):[ \t]*(.*)$/.exec(a);if(!d)continue;let l=d[1]??"",p=(d[2]??"").trim();!l||Ct.has(l)||p===""&&s+1<t.length&&/^[ \t]+\S/.test(t[s+1]??"")||/^[|>][+-]?\d*$/.test(p)||i.push({key:l,value:wl(p)})}return i}function eo(n,r){let e=Object.entries(r).filter(([y])=>kl.test(y)&&!Ct.has(y));if(e.length===0)return n;let t=String(n??""),i=t.startsWith("\uFEFF"),s=i?t.slice(1):t,a=/^(---\r?\n)([\s\S]*?)(\r?\n---(?:\r?\n|$))/.exec(s);if(!a){let y=s.includes(`\r
`)?`\r
`:`
`,w=e.map(([_,T])=>`${_}: ${Tn(T)}`),b=`---${y}${w.join(y)}${y}---${y}`;return`${i?"\uFEFF":""}${b}${s}`}let d=a[1],l=a[2],p=a[3],h=s.slice(a[0].length),u=d.includes(`\r
`)?`\r
`:`
`,v=new Map(e),f=l.split(/\r?\n/),x=[];for(let y=0;y<f.length;y++){let w=f[y];if(!w.trim()||/^\s/.test(w)||w.trimStart().startsWith("#")){x.push(w);continue}let b=/^([A-Za-z0-9_-]+):[ \t]*(.*)$/.exec(w);if(!b){x.push(w);continue}let _=b[1],T=(b[2]??"").trim();if(!v.has(_)){x.push(w);continue}if(T===""&&y+1<f.length&&/^[ \t]+\S/.test(f[y+1]??"")||/^[|>][+-]?\d*$/.test(T)){v.delete(_),x.push(w);continue}x.push(`${_}: ${Tn(v.get(_))}`),v.delete(_)}for(let[y,w]of v)x.push(`${y}: ${Tn(w)}`);return`${i?"\uFEFF":""}${d}${x.join(u)}${p}${h}`}function $l(n){let r=0;for(let e of n)e&&(r+=e.split(/\r?\n/).length);return r}var ce=class extends P{constructor(){super(...arguments);this.diffError="";this.busy=!1;this.editOpen=!1;this.fieldOrder=[];this.originalFields={};this.fieldDrafts={};this.activeTab="changes";this.lastDraftKey=""}static{this.styles=[B,ie,M`
      :host {
        display: block;
        color: var(--vscode-foreground, #0f172a);
        font-family: var(--vscode-font-family);
      }

      .card {
        display: flex;
        flex-direction: column;
        gap: 12px;
      }

      .hero {
        padding: 15px 16px;
        border: 1px solid var(--escurel-border);
        border-left: 4px solid #0b4f4a;
        border-radius: 10px;
        background: var(--vscode-sideBar-background, #f8fafc);
        display: flex;
        flex-direction: column;
        gap: 10px;
      }

      .hero.is-conflict {
        border-left-color: #b45309;
      }

      .hero.is-create {
        border-left-color: #15803d;
      }

      .hero-top {
        display: flex;
        align-items: flex-start;
        justify-content: space-between;
        gap: 12px;
        flex-wrap: wrap;
      }

      .hero-main {
        flex: 1 1 240px;
        min-width: 0;
        display: flex;
        flex-direction: column;
        gap: 4px;
      }

      .verdict-row {
        display: flex;
        align-items: center;
        flex-wrap: wrap;
        gap: 8px;
        font-size: 0.84em;
      }

      .verdict-pill {
        display: inline-flex;
        align-items: center;
        font-size: 0.78em;
        font-weight: 700;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        padding: 2px 8px;
        border-radius: 999px;
        background: #e6f4f1;
        color: #0b4f4a;
        border: 1px solid #99d5ce;
      }

      .verdict-pill.is-create {
        background: #dcfce7;
        color: #166534;
        border-color: #86efac;
      }

      .verdict-pill.is-conflict {
        background: #fef3c7;
        color: #92400e;
        border-color: #fcd34d;
      }

      .headline {
        margin: 0;
        font-size: 1.22em;
        line-height: 1.28;
        font-weight: 700;
        overflow-wrap: anywhere;
      }

      .impact {
        margin: 0;
        font-size: 0.93em;
      }

      .reason-callout {
        padding: 8px 11px;
        border-radius: 7px;
        background: var(--vscode-editor-background, #ffffff);
        border: 1px solid var(--escurel-border);
        font-size: 0.9em;
      }

      .reason-label {
        font-size: 0.76em;
        font-weight: 700;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        color: var(--escurel-muted);
        margin-right: 6px;
      }

      .actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        flex: none;
      }

      button {
        font: inherit;
        padding: 5px 11px;
        border-radius: 7px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground);
        cursor: pointer;
        white-space: nowrap;
      }

      button.primary {
        background: var(--vscode-button-background, #0b4f4a);
        color: var(--vscode-button-foreground, #ffffff);
        border-color: transparent;
        font-weight: 600;
      }

      button.ghost {
        background: transparent;
        border-color: var(--escurel-border);
        color: var(--escurel-muted);
        font-size: 0.88em;
      }

      button.ghost:hover:not(:disabled) {
        color: var(--vscode-foreground, #0f172a);
        background: var(--vscode-list-hoverBackground, #f1f5f9);
      }

      button:disabled {
        opacity: 0.55;
        cursor: not-allowed;
      }

      .banner {
        padding: 7px 11px;
        border-radius: 7px;
        border: 1px solid var(--escurel-border);
        font-size: 0.88em;
      }

      .banner.error {
        border-color: var(--vscode-errorForeground, #b91c1c);
        color: var(--vscode-errorForeground, #b91c1c);
      }

      .banner.warn {
        color: #92400e;
        background: #fffbeb;
        border-color: #fcd34d;
        font-weight: 600;
      }

      .fields-grid {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
        gap: 8px;
      }

      .field-card {
        padding: 8px 10px;
        border: 1px solid var(--escurel-border);
        border-radius: 7px;
        background: var(--vscode-editor-background, #ffffff);
        display: flex;
        flex-direction: column;
        gap: 3px;
        min-width: 0;
      }

      .field-card.changed {
        border-color: #fcd34d;
        background: #fffbeb;
      }

      .field-card.added {
        border-color: #86efac;
        background: #f0fdf4;
      }

      .field-card.removed {
        border-color: #fca5a5;
        background: #fef2f2;
      }

      .field-label {
        font-size: 0.76em;
        font-weight: 600;
        color: var(--escurel-muted);
      }

      .field-value {
        font-size: 0.9em;
        overflow-wrap: anywhere;
      }

      .field-from {
        text-decoration: line-through;
        color: #991b1b;
        margin-right: 6px;
      }

      .field-to {
        font-weight: 600;
        color: #166534;
      }

      .edit-panel {
        border: 1px solid var(--escurel-border);
        border-radius: 9px;
        background: var(--vscode-editor-background, #ffffff);
        padding: 12px;
        display: flex;
        flex-direction: column;
        gap: 10px;
      }

      .edit-grid {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
        gap: 8px 12px;
      }

      .edit-field {
        display: flex;
        flex-direction: column;
        gap: 3px;
      }

      .edit-field label {
        font-size: 0.78em;
        font-weight: 600;
        color: var(--escurel-muted);
      }

      .edit-field input {
        font: inherit;
        font-size: 0.9em;
        padding: 5px 8px;
        border-radius: 6px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, #ffffff);
        color: var(--vscode-input-foreground, #0f172a);
        box-sizing: border-box;
      }

      .edit-field input.is-dirty {
        border-color: #0b6b63;
        background: color-mix(in srgb, #0b6b63 6%, var(--vscode-input-background, #ffffff));
      }

      .section-heading {
        font-size: 0.74em;
        font-weight: 700;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        color: var(--escurel-muted);
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }

      .tabs {
        display: flex;
        gap: 6px;
        border-bottom: 1px solid var(--escurel-border);
        padding-bottom: 8px;
      }

      .tab-btn {
        padding: 4px 10px;
        border-radius: 6px;
        border: 1px solid transparent;
        background: transparent;
        color: var(--escurel-muted);
        font-size: 0.86em;
        font-weight: 600;
      }

      .tab-btn.active {
        background: #e6f4f1;
        color: #0b4f4a;
        border-color: #99d5ce;
      }

      .block-card {
        border: 1px solid var(--escurel-border);
        border-radius: 7px;
        padding: 10px 12px;
        background: var(--vscode-editor-background, #ffffff);
      }

      .block-head {
        display: flex;
        align-items: center;
        gap: 8px;
        font-size: 0.82em;
        font-weight: 600;
        color: var(--escurel-muted);
        margin-bottom: 5px;
      }

      .kind-pill {
        font-size: 0.85em;
        padding: 1px 7px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        color: var(--vscode-foreground, #0f172a);
      }

      .kind-pill.insert {
        color: #166534;
        border-color: #86efac;
        background: #f0fdf4;
      }

      .kind-pill.delete {
        color: #991b1b;
        border-color: #fca5a5;
        background: #fef2f2;
      }

      .kind-pill.replace {
        color: #92400e;
        border-color: #fcd34d;
        background: #fffbeb;
      }

      .block-body {
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        font-size: 0.9em;
        line-height: 1.45;
      }

      .preview-card {
        padding: 12px 15px;
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        background: var(--vscode-editor-background, #ffffff);
        line-height: 1.5;
      }

      details.diff-disclosure {
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        padding: 8px 11px;
        background: var(--vscode-sideBar-background, #f8fafc);
      }

      details.diff-disclosure > summary {
        cursor: pointer;
        font-size: 0.86em;
        font-weight: 600;
        color: var(--escurel-muted);
        user-select: none;
      }

      .diff-content {
        margin-top: 10px;
        display: flex;
        flex-direction: column;
        gap: 8px;
      }

      .diff-content pre {
        margin: 0;
        padding: 10px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-textCodeBlock-background, #f1f5f9);
        overflow: auto;
        white-space: pre-wrap;
        font-size: 0.84em;
      }

      .tech-meta {
        margin: 0;
        font-size: 0.82em;
        color: var(--escurel-muted);
        display: grid;
        grid-template-columns: max-content 1fr;
        gap: 2px 10px;
      }

      .tech-meta dt {
        font-weight: 600;
      }

      .tech-meta dd {
        margin: 0;
        font-family: var(--vscode-editor-font-family, ui-monospace, SFMono-Regular, monospace);
        overflow-wrap: anywhere;
      }
    `]}willUpdate(e){if(e.has("draft")||e.has("diff")){let t=`${this.draft?.draft_id??""}::${this.draft?.content_sha256??""}`;if(t!==this.lastDraftKey&&(this.lastDraftKey=t,this.resetEditState(),this.draft)){let i=$e(this.draft,this.diff,this.targetTitle);this.activeTab=i.defaultTab}}}resetEditState(){this.editOpen=!1;let e=this.draft?Zs(this.draft.content??""):[],t={},i=[];for(let s of e)s.key in t||i.push(s.key),t[s.key]=s.value;this.fieldOrder=i,this.originalFields=t,this.fieldDrafts={...t}}get dirtyEdits(){let e={};for(let t of this.fieldOrder){let i=this.fieldDrafts[t]??"",s=this.originalFields[t]??"";i!==s&&(e[t]=i)}return e}getEditedContent(){if(!this.draft)return;let e=this.dirtyEdits;if(Object.keys(e).length!==0)return eo(this.draft.content??"",e)}emitApprove(){if(!this.draft||this.busy)return;let e=this.getEditedContent();this.dispatchEvent(new CustomEvent("draft-approve",{detail:{draft:this.draft,...e!==void 0?{editedContent:e}:{}},bubbles:!0,composed:!0}))}emitDiscard(){!this.draft||this.busy||this.dispatchEvent(new CustomEvent("draft-discard",{detail:{draft:this.draft},bubbles:!0,composed:!0}))}render(){let e=this.draft;if(!e)return c;let t=$e(e,this.diff,this.targetTitle),i=this.diff?ur(this.diff):void 0,s=e.author==="anonymous"?"Local agent":e.author,a=this.dirtyEdits,d=Object.keys(a).length>0,l=d?"Approve with edit":t.approveLabel,p=i?i.frontmatterChanges.length:t.keyFields.length,h=i?$l(i.blockChanges.map(y=>y.preview)):t.renderedBody?t.renderedBody.split(/\r?\n/).length:0,u=`Diff (${p} field${p===1?"":"s"} \xB7 ${h} line${h===1?"":"s"})`,v=!!t.renderedBody,f=!t.isNewPage&&t.blockChanges.length>0,x=this.activeTab==="changes"&&!f&&v?"preview":this.activeTab;return o`
      <div class="card" data-draft-review=${e.draft_id}>
        <section class=${`hero is-${t.verdict}`} aria-label="Approval brief">
          <div class="hero-top">
            <div class="hero-main">
              <div class="verdict-row">
                <span class=${`verdict-pill is-${t.verdict}`}>${t.verdictLabel}</span>
                <span class="muted">
                  Proposed by ${s}${e.created_at?` \xB7 ${re(e.created_at)}`:""}
                </span>
              </div>
              <h2 class="headline">${t.headline}</h2>
              <p class="impact">${t.effectSummary}</p>
            </div>
            <div class="actions">
              ${this.fieldOrder.length>0?o`<button
                    type="button"
                    class="ghost"
                    data-action="toggle-edit"
                    aria-expanded=${this.editOpen?"true":"false"}
                    ?disabled=${this.busy}
                    @click=${()=>{this.editOpen=!this.editOpen}}
                  >
                    ${this.editOpen?"Done editing":"Correct a field"}
                  </button>`:c}
              <button
                type="button"
                class="primary draft-approve"
                ?disabled=${this.busy}
                @click=${()=>this.emitApprove()}
              >
                ${this.busy&&this.busyAction==="approve"?o`<span class="escurel-spinner" aria-hidden="true"></span>Approving…`:l}
              </button>
              <button
                type="button"
                class="draft-discard"
                ?disabled=${this.busy}
                @click=${()=>this.emitDiscard()}
              >
                Discard
              </button>
            </div>
          </div>
          ${t.reason?o`<div class="reason-callout">
                <span class="reason-label">Why</span>
                <span>${t.reason}</span>
              </div>`:c}
        </section>

        ${this.diffError?o`<div class="banner error" role="alert">
              Could not load diff: ${this.diffError} Review the proposed Markdown below.
            </div>`:c}
        ${t.baseMoved?o`<div class="banner warn">Target changed since draft — promotion may need a merge.</div>`:c}

        ${this.editOpen&&this.fieldOrder.length>0?o`<section class="edit-panel" aria-label="Correct draft fields">
              <div class="section-heading">
                <span>Correct a field</span>
                ${d?o`<button
                      type="button"
                      class="ghost"
                      @click=${()=>{this.fieldDrafts={...this.originalFields}}}
                    >
                      Reset edits
                    </button>`:c}
              </div>
              <div class="edit-grid">
                ${this.fieldOrder.map(y=>o`
                    <div class="edit-field">
                      <label for=${`draft-edit-${e.draft_id}-${y}`}>${y}</label>
                      <input
                        id=${`draft-edit-${e.draft_id}-${y}`}
                        type="text"
                        class=${a[y]!==void 0?"is-dirty":""}
                        data-edit-field=${y}
                        .value=${this.fieldDrafts[y]??""}
                        @input=${w=>{this.fieldDrafts={...this.fieldDrafts,[y]:w.target.value}}}
                      />
                    </div>
                  `)}
              </div>
            </section>`:c}

        ${t.keyFields.length?o`<div class="fields-grid">
              ${t.keyFields.map(y=>o`
                  <div class=${`field-card ${y.kind}`}>
                    <span class="field-label" title=${y.key}>${y.label}</span>
                    <span class="field-value">
                      ${y.kind==="changed"?o`<span class="field-from">${Fe(y.key,y.fromText)||"\u2014"}</span><span class="field-to">→ ${Fe(y.key,y.toText)||"\u2014"}</span>`:y.kind==="removed"?o`<span class="field-from">${Fe(y.key,y.fromText)||"\u2014"}</span>`:y.kind==="added"?o`<span class="field-to">+ ${Fe(y.key,y.toText)||"\u2014"}</span>`:o`${Fe(y.key,y.toText)||"\u2014"}`}
                    </span>
                  </div>
                `)}
            </div>`:c}

        ${f||v?o`
              ${f&&v?o`<div class="tabs" role="tablist" aria-label="Draft content view">
                    <button
                      type="button"
                      role="tab"
                      aria-selected=${x==="changes"?"true":"false"}
                      class=${`tab-btn${x==="changes"?" active":""}`}
                      @click=${()=>{this.activeTab="changes"}}
                    >
                      Changes (${t.blockChanges.length})
                    </button>
                    <button
                      type="button"
                      role="tab"
                      aria-selected=${x==="preview"?"true":"false"}
                      class=${`tab-btn${x==="preview"?" active":""}`}
                      @click=${()=>{this.activeTab="preview"}}
                    >
                      Preview
                    </button>
                  </div>`:c}
              ${x==="changes"&&f?o`${t.blockChanges.map(y=>o`
                      <div class="block-card">
                        <div class="block-head">
                          <span class=${`kind-pill ${y.kind}`}>${y.kindLabel}</span>
                          <span>${y.anchor}</span>
                        </div>
                        <div class="block-body">${y.preview}</div>
                      </div>
                    `)}`:v?o`<div class="preview-card md">${G(t.renderedBody)}</div>`:c}
            `:c}

        <details class="diff-disclosure">
          <summary>${u}</summary>
          <div class="diff-content">
            ${i&&i.frontmatterChanges.length?o`<div class="fields-grid">
                  ${i.frontmatterChanges.map(y=>o`
                      <div class=${`field-card ${y.kind}`}>
                        <span class="field-label">${y.key}</span>
                        <span class="field-value">
                          ${y.kind==="changed"?o`<span class="field-from">${y.fromText||"\u2014"}</span><span class="field-to">→ ${y.toText||"\u2014"}</span>`:y.kind==="removed"?o`<span class="field-from">${y.fromText||"\u2014"}</span>`:o`<span class="field-to">+ ${y.toText||"\u2014"}</span>`}
                        </span>
                      </div>
                    `)}
                </div>`:c}
            <dl class="tech-meta">
              <dt>Target</dt>
              <dd>${e.target_page_id}</dd>
              <dt>Draft ID</dt>
              <dd>${e.draft_id}</dd>
              ${e.base_sha256?o`<dt>Base SHA</dt><dd>${e.base_sha256.slice(0,16)}</dd>`:c}
            </dl>
            <pre>${d?this.getEditedContent():e.content}</pre>
          </div>
        </details>
      </div>
    `}};g([k({attribute:!1})],ce.prototype,"draft",2),g([k({attribute:!1})],ce.prototype,"diff",2),g([k({type:String})],ce.prototype,"targetTitle",2),g([k({type:String})],ce.prototype,"diffError",2),g([k({type:Boolean})],ce.prototype,"busy",2),g([k({type:String})],ce.prototype,"busyAction",2),g([m()],ce.prototype,"editOpen",2),g([m()],ce.prototype,"fieldOrder",2),g([m()],ce.prototype,"originalFields",2),g([m()],ce.prototype,"fieldDrafts",2),g([m()],ce.prototype,"activeTab",2);customElements.get("escurel-draft-review")||customElements.define("escurel-draft-review",ce);function _l(){return{setTimeout:(n,r)=>globalThis.setTimeout(n,r),clearTimeout:n=>globalThis.clearTimeout(n)}}var Er=class{constructor(r={}){this.entries=new Map;this.inFlight=new Map;this.holdMs=r.holdMs??8e3,this.scheduler=r.scheduler??_l(),this.now=r.now??Date.now,this.onChange=r.onChange,this.onCommitted=r.onCommitted,this.onCommitError=r.onCommitError}get size(){return this.entries.size}get pending(){return[...this.entries.values()].map(({id:r,item:e,enqueuedAt:t,commitAt:i})=>({id:r,item:e,enqueuedAt:t,commitAt:i}))}has(r){return this.entries.has(r)}get(r){let e=this.entries.get(r);if(e)return{id:e.id,item:e.item,enqueuedAt:e.enqueuedAt,commitAt:e.commitAt}}enqueue(r,e,t){let i=this.entries.get(r);i&&this.scheduler.clearTimeout(i.timer);let s=this.now(),a=s+this.holdMs,d=this.scheduler.setTimeout(()=>{this.commitOne(r)},this.holdMs);this.entries.set(r,{id:r,item:e,enqueuedAt:s,commitAt:a,commitFn:t,timer:d}),this.emitChange()}undo(r){let e=this.entries.get(r);return e?(this.scheduler.clearTimeout(e.timer),this.entries.delete(r),this.emitChange(),!0):!1}async flushNow(){let e=[...this.entries.keys()].map(t=>this.commitOne(t));await Promise.all([...e,...this.inFlight.values()])}commitOne(r){let e=this.entries.get(r);if(!e)return this.inFlight.get(r)??Promise.resolve();this.scheduler.clearTimeout(e.timer),this.entries.delete(r),this.emitChange();let t=(async()=>{try{await e.commitFn(),this.onCommitted?.(e.id,e.item)}catch(i){this.onCommitError?.(e.id,e.item,i)}finally{this.inFlight.delete(r)}})();return this.inFlight.set(r,t),t}emitChange(){this.onChange?.(this.pending)}};function Sl(n){let r=n.provenance?.conversation;if(typeof r!="string")return;let e=r.trim();return e||void 0}function Rl(n){if(!n)return Number.NEGATIVE_INFINITY;let r=Date.parse(n);return Number.isNaN(r)?Number.NEGATIVE_INFINITY:r}function In(n){if(n.length===0)return[];let r=new Map,e=0;for(let i of n){let s=Sl(i),a=s?`conv:${s}`:i.event_id,d=r.get(a);d?d.events.push(i):r.set(a,{...s?{conversationId:s}:{},events:[i],order:e++})}let t=[];for(let[i,s]of r){let a=s.events.map((h,u)=>({ev:h,ms:Rl(h.at),idx:u})).sort((h,u)=>h.ms!==u.ms?u.ms-h.ms:h.idx-u.idx),d=a.map(h=>h.ev),l=a.find(h=>h.ev.at)?.ev??null,p=d.find(h=>typeof h.title=="string"&&h.title.trim())?.title?.trim()??d[0].event_id;t.push({group:{key:i,...s.conversationId?{conversationId:s.conversationId}:{},eventIds:d.map(h=>h.event_id),events:d,count:d.length,latestTimestamp:l?.at??null,representativeTitle:p},sortMs:a[0]?.ms??Number.NEGATIVE_INFINITY,order:s.order})}return t.sort((i,s)=>i.sortMs!==s.sortMs?s.sortMs-i.sortMs:i.order-s.order),t.map(i=>i.group)}var to=600;function Se(n){return typeof n=="string"?oe(n,to).trim():""}function En(n){let r=(n.body??"").trim();if(n.label_skill!=="escurel:run")return r==="{}"||r==="[]"||r==="null"?"":oe(r,to);let e=Mt(n);switch(n.title){case"run-started":return"Run started.";case"run-attempt":{let t=Se(e.outcome)||"ended",i=pr(e.started_at,e.ended_at),s=Se(e.error);return`Attempt ${typeof e.attempt=="number"?e.attempt:"?"} ${t}${i?` after ${i}`:""}${s?`: ${s}`:"."}`}case"run-finished":{let t=Se(e.status),i=Se(e.summary)||Se(e.reason)||Se(e.error);return[`Run ${t?ye(t):"finished"}.`,i].filter(Boolean).join(" ")}case"run-progress":{let t=Array.isArray(e.plan)?e.plan:[],i=t.filter(s=>s?.status==="completed").length;return t.length?`Progress: ${i} of ${t.length} steps done.`:"The agent reported progress."}case"run-inject":return Se(e.text)?`Message to the agent: ${Se(e.text)}`:"A message was sent to the agent.";default:return Se(e.summary)||Se(e.reason)}}function Cn(n){let r=(n.body??"").trim();return r.startsWith("{")&&r!=="{}"}var Tl=["summary","message","text","body","description","title","reason"];function Ot(n){return n.replace(/```[\s\S]*?```/g," ").replace(/^\s*---\s*[\s\S]*?\s*---\s*/," ").replace(/---\s*(?:title|name|id|skill|kind)\s*:[\s\S]*?---\s*/gi," ").replace(/\[\[[^\]|#]+::[^\]|#]+(?:#[^\]|]*)?\|([^\]]+)\]\]/g,"$1").replace(/\[\[[^\]|#]+::([^\]|#]+)(?:#[^\]|]*)?\]\]/g,(r,e)=>String(e).replace(/[_-]+/g," ").trim()).replace(/`([^`]*)`/g,"$1").replace(/^\s*#{1,6}\s+/gm,"").replace(/[*_~>|]+/g," ").replace(/\[([^\]]+)\]\([^)]*\)/g,"$1").replace(/\s+/g," ").trim()}function Pn(n){let r=(n.body??"").trim();if(!r)return"";if(n.mime==="application/json"||r.startsWith("{")||r.startsWith("["))try{let t=JSON.parse(r);if(t&&typeof t=="object"&&!Array.isArray(t)){let i=t,s=[];for(let a of Tl){let d=i[a];typeof d=="string"&&d.trim()&&s.push(d.trim())}return Ot(s.join(" "))}return""}catch{}return Ot(r)}function io(n){let r=Ot(n.title??""),e=Pn(n).slice(0,240).trim();return[r,e].filter(Boolean).join(" ").replace(/\s+/g," ").trim().slice(0,320).trim()}function ft(n,r=280){let e=Pn(n);return e?e.length>r?`${e.slice(0,r-1).trimEnd()}\u2026`:e:""}function Mn(n){let r=[],e=new Set,t=/\[\[([^\]|#]+::[^\]|#]+)(?:#[^\]|]*)?(?:\|[^\]]*)?\]\]/g,i;for(;(i=t.exec(n))!==null;){let s=i[1].trim();!s||e.has(s)||(e.add(s),r.push(s))}return r}function so(n){if(n.source!=="ingest")return;let r=n.provenance;if(!r||typeof r!="object")return;let e=r.blob_id;if(typeof e!="string")return;let t=e.replace(/^sha256:/i,"").trim().toLowerCase();if(!/^[0-9a-f]{12,}$/.test(t))return;let i=(n.label_skill??"").trim()||"document";if(!i.startsWith("escurel:"))return`markdown/instances/${i}/doc-${t.slice(0,12)}.md`}function ro(n){return n==="escurel"||n.startsWith("escurel:")||n.startsWith("escurel-")}function Ar(n){return n.replace(/\.md$/i,"").replace(/[_-]+/g," ").replace(/\s+/g," ").trim().replace(/\b\w/g,r=>r.toUpperCase())}function Il(n){let r=n.frontmatter_excerpt;if(r&&typeof r=="object"){if(typeof r.title=="string"&&r.title.trim())return r.title.trim();if(typeof r.name=="string"&&r.name.trim())return r.name.trim()}return n.slug&&n.slug.trim()?Ar(n.slug):Ar(W(n.page_id)||Qe(n.page_id)||n.page_id)}var El=new Set(["the","and","for","from","with","this","that","into","have","been","will","about","after","before","under","over","between","across","during","until","against","sent","draft","review","check","all","are","but","not","was","were","has","had","can","may","one","two","per","via","new","old","now","our","your","its","their","der","die","das","und","f\xFCr","mit","von","auf","aus","bei","nach","\xFCber","eine","einer","eines","einem","einen","dem","den","des","ist","sind","wurde","wird"]);function Cr(n){let r=new Set;for(let e of n.toLowerCase().split(/[^a-z0-9äöüß]+/i))e.length<3||El.has(e)||/^20\d{2}$/.test(e)||/^q[1-4]$/.test(e)||r.add(e);return r}function Cl(n,r,e){let t=n.frontmatter_excerpt??{},i=Array.isArray(t.tags)?t.tags.join(" "):typeof t.tags=="string"?t.tags:"",s=typeof t.summary=="string"?t.summary:"",a=typeof t.statement=="string"?t.statement:"",d=typeof t.id=="string"?t.id:"";return[r,n.slug??"",d,i,s,a,e].join(" ")}function no(n,r){let e=0;for(let t of n)r.has(t)&&e++;return e}function oo(n,r,e){let i=[],s=new Set;for(let b of e?.wikilinkPages??[])!b.pageId||ro(b.skill)||s.has(b.pageId)||(s.add(b.pageId),i.push({pageId:b.pageId,title:b.title.trim()||Ar(W(b.pageId)),skill:b.skill,snippet:"",reason:"Referenced in event",confidence:"high",source:"wikilink",score:10}));let a=new Map;for(let b of r){if(!b.page_id||b.page_kind==="skill"||ro(b.skill)||s.has(b.page_id))continue;let _=Ot(b.snippet??""),T=a.get(b.page_id);if(!T)a.set(b.page_id,{hit:b,snippet:_});else{let E=b.score>T.hit.score?b:T.hit,z=b.score>T.hit.score?_||T.snippet:T.snippet||_;a.set(b.page_id,{hit:E,snippet:z})}}let d=[...a.values()].sort((b,_)=>_.hit.score-b.hit.score),l=e?.ingestDoc?.pageId,p=`${n.title??""} ${Pn(n)}`,h=Cr(p),u=Cr(n.title??""),v=[];for(let{hit:b,snippet:_}of d){let T=Il(b),E=typeof b.similarity=="number"?b.similarity:void 0,z=!!(l&&b.page_id===l),O=Cr(Cl(b,T,_)),X=Cr(`${T} ${b.slug??""}`),F=no(h,O),se=no(u,X),ve=E!==void 0&&E>=.45;if(!z&&!ve&&F<2&&se<1)continue;let be=v.length===0&&i.length===0,xe=E!==void 0&&E>=.55||F>=3||be&&(ve||se>=1||F>=2);v.push({pageId:b.page_id,title:T,skill:b.skill,snippet:_,reason:z?"Uploaded document":be&&xe?"Best match":"Semantic match",confidence:z?"medium":xe?"high":"medium",source:z?"ingest_doc":"semantic",score:b.score})}let f=e?.ingestDoc,x=!!(f&&v.some(b=>b.pageId===f.pageId)),y=!!(f&&!s.has(f.pageId)&&!x),w=Math.max(0,4-i.length-(y?1:0));for(let b of v){if(i.length>=4)break;s.has(b.pageId)||i.filter(_=>_.source==="semantic").length>=w&&b.source==="semantic"||(s.add(b.pageId),i.push(b))}return f&&!s.has(f.pageId)&&i.length<4&&(s.add(f.pageId),i.push({pageId:f.pageId,title:f.title.trim()||Ar(W(f.pageId)),skill:f.skill||"document",snippet:"",reason:"Uploaded document",confidence:i.length===0?"medium":"low",source:"ingest_doc",score:.1})),i.slice(0,4)}function Fn(n){let r=n.provenance?.triage_for_event_id;return typeof r=="string"&&r.trim()?r.trim():void 0}function Al(n){let r=[],e=Ot(n),t=e.length>240?`${e.slice(0,237).trimEnd()}\u2026`:e,i=/markdown\/instances\/[a-zA-Z0-9_-]+\/[a-zA-Z0-9._-]+\.md/g,s;for(;(s=i.exec(n))!==null;)r.push({pageId:s[0],rationale:t});for(let a of Mn(n))r.push({wikilink:a,rationale:t});return r}function ao(n,r,e){let t={helperEventId:n,...e.runId?{runId:e.runId}:{},mode:e.mode,...e.harness?{harness:e.harness}:{},status:"queued",steps:[],suggestedCandidates:[]},i=r.filter(d=>d.root_event_id===n||e.runId&&d.run_id===e.runId).slice().sort((d,l)=>(d.at??"").localeCompare(l.at??"")),s=new Set,a=d=>{for(let l of Al(d)){let p=l.pageId??l.wikilink??"";!p||s.has(p)||(s.add(p),t.suggestedCandidates.push(l))}};for(let d of i){!t.runId&&d.run_id&&(t.runId=d.run_id);let l;if(d.body&&d.body.trim().startsWith("{"))try{let p=JSON.parse(d.body);p&&typeof p=="object"&&(l=p)}catch{}if(d.title==="run-started")t.status==="queued"&&(t.status="running");else if(d.title==="run-progress"){t.status==="queued"&&(t.status="running");let p=l?.plan;if(Array.isArray(p)){let h=[];for(let u of p){let v=typeof u=="string"?u.trim():u&&typeof u=="object"&&typeof u.step=="string"?u.step.trim():"";v&&(h.push(v),a(v))}h.length&&(t.steps=h)}}else if(d.title==="run-finished"){let p=typeof l?.status=="string"?l.status.trim().toLowerCase():"",h=["failed","dead_letter","cancelled","error"].includes(p),u=v=>{if(!Array.isArray(v)||t.steps.length>0)return;let f=[];for(let x of v){let y=typeof x=="string"?x.trim():x&&typeof x=="object"&&typeof x.step=="string"?x.step.trim():"";y&&(f.push(y),a(y))}f.length&&(t.steps=f)};if(h){t.status="failed";let v=typeof l?.error=="string"&&l.error.trim()?l.error.trim():typeof l?.summary=="string"&&l.summary.trim()?l.summary.trim():"",f=typeof l?.reason=="string"&&l.reason.trim()?l.reason.trim():"";t.summary=v||(f&&f!=="permanent"?f:"Harness run failed. Open run to inspect the transcript.")}else if(t.status="completed",l){u(l.plan);let v=typeof l.summary=="string"&&l.summary.trim()?l.summary.trim():typeof l.note=="string"&&l.note.trim()?l.note.trim():void 0;v&&(t.summary=v,a(v))}else d.body?.trim()&&(t.summary=d.body.trim(),a(t.summary))}else if(d.title==="run-failed"){t.status="failed";let p=typeof l?.error=="string"&&l.error.trim()?l.error.trim():typeof l?.summary=="string"&&l.summary.trim()?l.summary.trim():d.body?.trim()||"Harness run failed.";t.summary=p}}return t}function lo(n,r){let e=r.skillId.trim();if(!e)throw new Error("A skill is required to ask a harness to triage this event.");let t=r.harness?.trim(),i=r.model?.trim(),s=r.thinking,a=r.runnerLabel?.trim(),d=r.runnerId?.trim(),l=a||(d?d.startsWith("runner:")?d:it(d):void 0),p={};t&&(p.harness=t),l&&(p.labels=[l]);let h=ft(n,500),u=[`Triage unassigned inbox event \`${n.event_id}\`.`,n.title?`Title: ${n.title}`:"",`Original skill: ${n.label_skill||"unknown"}`,n.source?`Source: ${n.source}`:"",r.linkedDocPageId?`Linked uploaded document: \`${r.linkedDocPageId}\``:"",h?`Excerpt: ${h}`:"","","Search the knowledge base with `search` and `list_instances` to find the best matching target record.",r.mode==="plan"?"Report the top 1\u20133 candidate `markdown/instances/...md` page IDs and a one-line reason for each via `report_progress`. Do not modify or assign the event yet.":`Call \`assign_event\` with \`event_id: "${n.event_id}"\` and the best matching \`instance_page_id\` (or create a new record first if none exists).`].filter((v,f,x)=>v!==""||f>0&&x[f-1]!=="");return{label_skill:e,source:"workbench",mime:"text/plain",title:`Triage: ${n.title||n.event_id}`,body:u.join(`
`).trim(),provenance:{manual:{mode:r.mode,...t?{harness:t}:{},...i?{model:i}:{},...s?{thinking:s}:{}},...p.harness||p.labels?{requires:p}:{},triage_for_event_id:n.event_id}}}function co(n,r){let e=ft(n,500);return[`Please triage unassigned Escurel inbox event \`${n.event_id}\`.`,n.title?`- Title: ${n.title}`:"",`- Skill: ${n.label_skill||"unknown"}`,n.source?`- Source: ${n.source}`:"",r?`- Uploaded document: \`${r}\``:"",e?`- Excerpt: ${e}`:"","","Use `search` (and `list_instances` if needed) to find the best matching record, confirm it briefly, and assign it with `assign_event` (`event_id`, `instance_page_id`). If no suitable record exists, suggest creating one first."].filter((i,s,a)=>i!==""||s>0&&a[s-1]!=="").join(`
`).trim()}function Pl(n){return n.toLowerCase().replace(/ä/g,"ae").replace(/ö/g,"oe").replace(/ü/g,"ue").replace(/ß/g,"ss").normalize("NFD").replace(/[\u0300-\u036f]/g,"").replace(/[^a-z0-9]+/g,"-").replace(/^-+|-+$/g,"").slice(0,64).replace(/-+$/g,"")||`record-${Date.now()}`}function An(n){return/^[a-zA-Z0-9._-]+$/.test(n)?n:JSON.stringify(n)}function uo(n,r){let e=r.title.trim()||r.event.title?.trim()||"Untitled record",t=Pl(e),i=`markdown/instances/${n.id}/${t}.md`,s=new Set(n.required_frontmatter??[]),a=new Map((n.fields??[]).map(f=>[f.name,f])),d=r.fieldValues??{},l=["---","kind: instance",`id: ${An(t)}`,`skill: ${An(n.id)}`],p=new Set(["kind","id","skill"]),h=(f,x)=>{p.has(f)||!x.trim()||(p.add(f),l.push(`${f}: ${An(x.trim())}`))};s.has("name")||!s.has("title")&&a.has("name")&&!a.has("title")?h("name",d.name||e):h("title",d.title||e);for(let f of s){if(p.has(f))continue;let x=a.get(f),y=d[f]?.trim();if(y)h(f,y);else if(f==="at"||x?.kind==="date"||x?.kind==="datetime"){let w=(r.event.at??"").trim(),b=x?.kind==="date"?w?w.slice(0,10):new Date().toISOString().slice(0,10):w||new Date().toISOString();h(f,b)}else x?.kind==="enum"&&x.values&&x.values.length>0?h(f,x.values[0]):x?.kind==="bool"?h(f,"false"):(x?.kind==="int"||x?.kind==="float")&&h(f,"0")}for(let[f,x]of Object.entries(d))!p.has(f)&&x.trim()&&h(f,x);l.push("---");let u=["",`# ${e}`,""],v=(r.summary??"").trim()||ft(r.event,500);if(v&&u.push(v,""),r.linkedDocPageId){let f=W(r.linkedDocPageId),x=r.linkedDocPageId.split("/")[2]||"document";f&&u.push(`Source document: [[${x}::${f}]]`,"")}return u.push(`Created from inbox event \`${r.event.event_id}\`.`,""),{pageId:i,content:l.join(`
`)+u.join(`
`)}}var Ml=2500,po=9e4,Fl=6,Dl=2;function Nt(n){return n==="escurel"||n.startsWith("escurel:")||n.startsWith("escurel-")}function Ll(n){return!Nt(n.id)&&n.backend?.kind==="markdown"&&n.capabilities?.writable===!0}function qe(n,r,e){if(r){if(typeof r.title=="string"&&r.title.trim())return r.title.trim();if(typeof r.name=="string"&&r.name.trim())return r.name.trim()}return(e&&e.trim()||W(n)||Qe(n)||n).replace(/\.md$/i,"").replace(/[_-]+/g," ").replace(/\s+/g," ").trim().replace(/\b\w/g,i=>i.toUpperCase())}var R=class extends P{constructor(){super(...arguments);this.hideHeader=!1;this.holdMs=8e3;this.inlinePreview=!1;this.pushActive=!1;this.tab="inbox";this.inbox={events:[],hasMore:!1};this.queueFilter="all";this.inboxFilter="all";this.drafts=[];this.canListDrafts=!1;this.draftDiffsById={};this.draftDiffErrorsById={};this.stackMode=!1;this.stackQueueIds=[];this.stackSkippedIds=[];this.stackTotal=0;this.heldDecisions=[];this.log={events:[],hasMore:!1};this.logLabelFilter="escurel:run";this.logLabel="";this.skills=[];this.runtimes=[];this.loading=!1;this.errorMessage="";this.statusMessage="";this.candidatesByEvent={};this.candidatesLoadingByEvent={};this.ingestDocByEvent={};this.resolvedTitlesByPage={};this.assignDrafts={};this.canDismiss=!1;this.assistExpandedByEvent={};this.assistMode="search";this.spotlightQuery="";this.spotlightSkill="";this.spotlightResults=[];this.spotlightLoading=!1;this.spotlightTouched=!1;this.harnessMode="plan";this.triageTargetSelection={};this.assignedTargetSelection={};this.harnessTriageByEvent={};this.createSkillId="";this.createTitle="";this.createNotes="";this.createFields={};this.creating=!1;this.previewOpen=!1;this.previewLoading=!1;this.previewError="";this.triggerOpen=!1;this.triggeringEventKey="";this.triggeredRunByEvent={};this.candidateReqSeq=new Map;this.spotlightReqSeq=0;this.harnessPollStartedAt=new Map;this.isConnectedLive=!1;this.pendingPushRefresh=!1;this.decisionQueue=this.createDecisionQueue();this.onWindowKeydown=e=>{if(e.key==="Escape"){this.previewOpen?this.previewOpen=!1:this.stackMode&&(this.stackMode=!1);return}if(e.metaKey||e.ctrlKey||e.altKey||(typeof e.composedPath=="function"?e.composedPath():[e.target]).some(d=>d instanceof HTMLElement&&(d.tagName==="INPUT"||d.tagName==="TEXTAREA"||d.tagName==="SELECT"||d.isContentEditable)))return;let s=e.key.toLowerCase();if(s==="z"&&this.heldDecisions.length>0){e.preventDefault(),this.undoLastDecision();return}if(!this.stackMode)return;let a=this.currentStackDraft;if(a)if(s==="a"){e.preventDefault();let d=this.renderRoot.querySelector("escurel-draft-review");this.decideDraftInStack(a,"approve",d?.getEditedContent())}else s==="r"?(e.preventDefault(),this.decideDraftInStack(a,"discard")):s==="s"&&(e.preventDefault(),this.skipCurrentStackDraft())}}createDecisionQueue(){return new Er({holdMs:this.holdMs,onChange:e=>{this.heldDecisions=e,e.length?(!this.lastHeldId||!e.some(t=>t.id===this.lastHeldId))&&(this.lastHeldId=e[e.length-1].id):this.lastHeldId=void 0,this.emitCountsChanged()},onCommitted:(e,t)=>{this.drafts=this.drafts.filter(i=>i.draft_id!==t.draft.draft_id),this.emitCountsChanged()},onCommitError:(e,t,i)=>{this.drafts.some(s=>s.draft_id===t.draft.draft_id)||(this.drafts=[t.draft,...this.drafts]),this.errorMessage=`Failed to ${t.action} "${t.title}": ${Z(i)}`,this.emitCountsChanged()}})}static{this.styles=[B,ze,ie,M`
      :host {
        display: flex;
        flex-direction: column;
        height: 100%;
        min-height: 0;
        container-type: inline-size;
        background: var(--vscode-editor-background, #ffffff);
        color: var(--vscode-foreground, #0f172a);
        font-family: var(--vscode-font-family);
      }

      header.panel-header {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        padding: 10px 14px;
        background: var(--vscode-sideBar-background, #f8fafc);
        border-bottom: 1px solid var(--escurel-border);
      }

      .title {
        font-weight: 600;
        margin-right: auto;
      }

      .tabs {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 4px;
        padding: 6px 14px;
        border-bottom: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
      }

      .tab-btn {
        background: transparent;
        border: 1px solid transparent;
        border-radius: 6px;
        padding: 4px 10px;
        color: var(--escurel-muted);
      }

      .tab-btn[aria-selected='true'] {
        color: var(--vscode-foreground, #0f172a);
        background: var(--vscode-editor-background, #ffffff);
        border-color: var(--escurel-border);
        font-weight: 600;
      }

      .tabs-spacer {
        margin-right: auto;
      }

      .tabs-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }

      .runner-offline-btn {
        display: inline-flex;
        align-items: center;
        gap: 5px;
        padding: 3px 10px;
        border-radius: 999px;
        font-size: 0.82em;
        font-weight: 500;
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground, #b45309));
        background: color-mix(in srgb, currentColor 10%, transparent);
        border: 1px solid color-mix(in srgb, currentColor 32%, transparent);
        cursor: pointer;
      }

      .runner-offline-btn:hover {
        background: color-mix(in srgb, currentColor 16%, transparent);
      }

      .badge {
        display: inline-flex;
        align-items: center;
        padding: 2px 8px;
        border-radius: 999px;
        font-size: 0.76em;
        font-weight: 600;
        border: 1px solid var(--escurel-border);
        white-space: nowrap;
      }

      .badge.ok,
      .badge.warn,
      .badge.bad,
      .badge.accent,
      .badge.teal {
        background: color-mix(in srgb, currentColor 11%, transparent);
        border-color: color-mix(in srgb, currentColor 30%, transparent);
      }

      .badge.ok {
        color: var(--vscode-charts-green, #15803d);
      }
      .badge.warn {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground, #b45309));
      }
      .badge.bad {
        color: var(--vscode-errorForeground, #b91c1c);
      }
      .badge.accent {
        color: var(--vscode-textLink-foreground, #1d4ed8);
      }
      .badge.teal {
        color: #0b6b63;
      }

      .event-status-dot {
        display: inline-block;
        width: 6px;
        height: 6px;
        border-radius: 999px;
        background: currentColor;
        margin-right: 5px;
        flex: none;
      }

      .skill-pill {
        display: inline-flex;
        align-items: center;
        padding: 1px 7px;
        border-radius: 999px;
        font-size: 0.75em;
        font-weight: 500;
        color: var(--escurel-muted);
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        white-space: nowrap;
      }

      .field {
        display: flex;
        flex-direction: column;
        gap: 4px;
      }

      .field label {
        font-size: 0.8em;
        font-weight: 600;
        color: var(--escurel-muted);
      }

      input[type='text'],
      select,
      textarea {
        font: inherit;
        padding: 6px 9px;
        border-radius: 7px;
        border: 1px solid var(--vscode-input-border, var(--escurel-border));
        background: var(--vscode-input-background, #ffffff);
        color: var(--vscode-input-foreground, #0f172a);
        box-sizing: border-box;
      }

      input[type='text']:focus,
      select:focus,
      textarea:focus {
        outline: 2px solid color-mix(in srgb, #0b6b63 35%, transparent);
        outline-offset: 0;
        border-color: #0b6b63;
      }

      textarea {
        min-height: 60px;
        resize: vertical;
      }

      .drawer-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }

      main.body {
        flex: 1;
        min-height: 0;
        overflow: hidden;
        display: flex;
        flex-direction: column;
      }

      main.body.log-view {
        overflow: auto;
        padding: 12px 14px;
        gap: 10px;
      }

      .banner-wrap {
        padding: 8px 14px 0;
        display: flex;
        flex-direction: column;
        gap: 6px;
        flex: none;
      }

      .banner {
        width: 100%;
        box-sizing: border-box;
        padding: 8px 11px;
        border-radius: 8px;
        border: 1px solid var(--escurel-border);
        font-size: 0.88em;
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }

      .banner.error {
        color: var(--vscode-errorForeground, #b91c1c);
        background: color-mix(in srgb, currentColor 10%, transparent);
        border-color: color-mix(in srgb, currentColor 28%, transparent);
      }

      .banner.ok {
        color: #0b6b63;
        background: color-mix(in srgb, #0b6b63 9%, transparent);
        border-color: color-mix(in srgb, #0b6b63 26%, transparent);
      }

      .banner-actions {
        display: flex;
        align-items: center;
        gap: 10px;
      }

      .inbox-tabpanel {
        flex: 1;
        min-height: 0;
        display: flex;
        flex-direction: column;
      }

      /* ── Master–Detail Split View ── */
      .triage-split {
        flex: 1;
        min-height: 0;
        display: grid;
        grid-template-columns: 300px minmax(0, 1fr);
      }

      .queue-pane {
        border-right: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        display: flex;
        flex-direction: column;
        min-height: 0;
        min-width: 0;
      }

      .queue-filters {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
        padding: 10px 10px 8px;
        border-bottom: 1px solid var(--escurel-border);
      }

      .filter-chip {
        font-size: 0.78em;
        font-weight: 500;
        padding: 3px 9px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-editor-background, #ffffff);
        color: var(--escurel-muted);
      }

      .filter-chip[aria-pressed='true'] {
        background: color-mix(in srgb, #0b6b63 12%, transparent);
        border-color: color-mix(in srgb, #0b6b63 35%, transparent);
        color: #084c46;
        font-weight: 600;
      }

      .queue-list {
        flex: 1;
        min-height: 0;
        overflow-y: auto;
        padding: 8px;
        display: flex;
        flex-direction: column;
        gap: 4px;
      }

      .inbox-row {
        width: 100%;
        text-align: left;
        padding: 9px 10px;
        border-radius: 8px;
        border: 1px solid transparent;
        background: transparent;
        color: inherit;
        display: flex;
        flex-direction: column;
        gap: 4px;
        cursor: pointer;
        box-sizing: border-box;
      }

      .inbox-row:hover {
        background: color-mix(in srgb, var(--vscode-foreground, #0f172a) 4%, transparent);
      }

      .inbox-row[aria-current='true'] {
        background: color-mix(in srgb, #0b6b63 11%, #ffffff);
        border-color: color-mix(in srgb, #0b6b63 26%, transparent);
      }

      .row-top {
        display: flex;
        align-items: baseline;
        justify-content: space-between;
        gap: 8px;
        min-width: 0;
      }

      .row-title {
        font-weight: 600;
        font-size: 0.9em;
        color: var(--vscode-foreground, #0f172a);
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
        min-width: 0;
        flex: 1;
      }

      .row-date {
        font-size: 0.74em;
        color: var(--escurel-muted);
        white-space: nowrap;
        font-variant-numeric: tabular-nums;
        flex: none;
      }

      .row-bottom {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        min-width: 0;
      }

      .row-meta {
        font-size: 0.78em;
        color: var(--escurel-muted);
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
        min-width: 0;
      }

      .row-state {
        display: inline-flex;
        align-items: center;
        font-size: 0.73em;
        font-weight: 600;
        white-space: nowrap;
        flex: none;
      }

      .row-state.teal {
        color: #0b6b63;
      }
      .row-state.warn {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground, #b45309));
      }
      .row-state.ok {
        color: var(--vscode-charts-green, #15803d);
      }
      .row-state.accent {
        color: var(--vscode-textLink-foreground, #1d4ed8);
      }
      .row-state.bad {
        color: var(--vscode-errorForeground, #b91c1c);
      }

      .queue-more {
        margin-top: 4px;
        width: 100%;
      }

      /* ── Right Triage Canvas ── */
      .detail-pane {
        min-height: 0;
        min-width: 0;
        overflow-y: auto;
        padding: 20px 24px 28px;
      }

      .detail-inner {
        max-width: 760px;
        margin: 0 auto;
        display: flex;
        flex-direction: column;
        gap: 16px;
      }

      .detail-header {
        display: flex;
        flex-direction: column;
        gap: 6px;
      }

      .detail-title-row {
        display: flex;
        align-items: flex-start;
        justify-content: space-between;
        gap: 12px;
      }

      .detail-title {
        margin: 0;
        font-size: 1.25em;
        font-weight: 650;
        line-height: 1.3;
        overflow-wrap: anywhere;
      }

      .event-meta {
        font-size: 0.84em;
        color: var(--escurel-muted);
        display: flex;
        flex-wrap: wrap;
        gap: 6px;
        align-items: center;
      }

      .preview-block {
        padding: 12px 14px;
        border-radius: 10px;
        background: var(--vscode-sideBar-background, #f8fafc);
        border: 1px solid var(--escurel-border);
        display: flex;
        flex-direction: column;
        gap: 8px;
      }

      .event-body {
        margin: 0;
        font-size: 0.91em;
        line-height: 1.5;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
      }

      .linked-doc-row {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        font-size: 0.84em;
        color: var(--escurel-muted);
        padding-top: 4px;
        border-top: 1px solid var(--escurel-border);
      }

      .diag-line {
        font-size: 0.84em;
        color: var(--escurel-muted);
      }

      .section-label {
        font-size: 0.74em;
        font-weight: 700;
        letter-spacing: 0.04em;
        text-transform: uppercase;
        color: var(--escurel-muted);
        margin: 0;
      }

      /* ── Assigned Card ── */
      .assigned-card {
        border: 1px solid var(--escurel-border);
        border-radius: 12px;
        padding: 14px 16px;
        background: var(--vscode-editor-background, #ffffff);
        display: flex;
        flex-direction: column;
        gap: 12px;
      }

      .assigned-head {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
      }

      .assigned-info {
        display: flex;
        flex-direction: column;
        gap: 4px;
        min-width: 0;
      }

      .assigned-title {
        font-weight: 600;
        font-size: 0.98em;
      }

      .assigned-run-row {
        border-top: 1px solid var(--escurel-border);
        padding-top: 10px;
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px 10px;
      }

      .assigned-run-row escurel-run-target {
        flex: 1 1 200px;
        min-width: 0;
      }

      .assigned-run-row escurel-run-target[expanded] {
        flex: 1 0 100%;
      }

      .assigned-run-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        flex: none;
      }

      /* ── Top Candidate Card ── */
      .candidate-primary {
        border: 1px solid color-mix(in srgb, #0b6b63 32%, var(--escurel-border));
        border-radius: 12px;
        padding: 15px 16px;
        background: color-mix(in srgb, #0b6b63 5%, var(--vscode-editor-background, #ffffff));
        display: flex;
        flex-direction: column;
        gap: 10px;
      }

      .candidate-head {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }

      .candidate-title-group {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        min-width: 0;
      }

      .candidate-title {
        font-size: 1.02em;
        font-weight: 650;
        color: var(--vscode-foreground, #0f172a);
        overflow-wrap: anywhere;
      }

      .candidate-snippet {
        margin: 0;
        font-size: 0.87em;
        line-height: 1.45;
        color: var(--escurel-muted);
        display: -webkit-box;
        -webkit-line-clamp: 2;
        -webkit-box-orient: vertical;
        overflow: hidden;
      }

      .candidate-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }

      .other-matches {
        border: 1px solid var(--escurel-border);
        border-radius: 10px;
        background: var(--vscode-editor-background, #ffffff);
        overflow: hidden;
      }

      .match-row {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        padding: 10px 12px;
        border-top: 1px solid var(--escurel-border);
      }

      .match-row:first-child {
        border-top: 0;
      }

      .match-row-main {
        display: flex;
        flex-direction: column;
        gap: 2px;
        min-width: 0;
        flex: 1;
      }

      .match-row-title {
        display: flex;
        align-items: center;
        gap: 7px;
        min-width: 0;
      }

      .match-row-name {
        font-weight: 600;
        font-size: 0.9em;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
        min-width: 0;
      }

      .match-row-snippet {
        font-size: 0.8em;
        color: var(--escurel-muted);
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
      }

      .match-row-actions {
        display: flex;
        align-items: center;
        gap: 6px;
        flex: none;
      }

      /* ── Harness Recommendation Card ── */
      .harness-card {
        border: 1px solid color-mix(in srgb, #1d4ed8 26%, var(--escurel-border));
        border-radius: 12px;
        padding: 13px 15px;
        background: color-mix(in srgb, #1d4ed8 4%, var(--vscode-editor-background, #ffffff));
        display: flex;
        flex-direction: column;
        gap: 8px;
      }

      .harness-card.failed {
        border-color: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 38%, var(--escurel-border));
        background: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 5%, var(--vscode-editor-background, #ffffff));
      }

      .harness-card.failed .section-label {
        color: var(--vscode-errorForeground, #b91c1c);
      }

      .harness-error-msg {
        margin: 0;
        font-size: 0.9em;
        line-height: 1.45;
        color: var(--vscode-errorForeground, #b91c1c);
        overflow-wrap: anywhere;
      }

      .harness-summary {
        font-size: 0.92em;
        line-height: 1.5;
      }

      .harness-summary :first-child {
        margin-top: 0;
      }

      .harness-summary :last-child {
        margin-bottom: 0;
      }

      .harness-steps {
        margin: 0;
        padding-left: 18px;
        font-size: 0.85em;
        color: var(--escurel-muted);
        display: flex;
        flex-direction: column;
        gap: 3px;
      }

      /* ── Guided Assignment Assistant ── */
      .assist-toggle {
        align-self: flex-start;
        background: transparent;
        border: 1px solid var(--escurel-border);
        color: var(--escurel-muted);
        font-size: 0.85em;
        font-weight: 500;
        padding: 5px 11px;
        border-radius: 8px;
      }

      .assist-toggle:hover {
        color: var(--vscode-foreground, #0f172a);
        background: var(--vscode-sideBar-background, #f8fafc);
      }

      .assist-box {
        border: 1px solid var(--escurel-border);
        border-radius: 12px;
        background: var(--vscode-editor-background, #ffffff);
        padding: 14px 16px;
        display: flex;
        flex-direction: column;
        gap: 12px;
      }

      .empty-match-lead {
        margin: 0;
        font-size: 0.92em;
        color: var(--escurel-muted);
      }

      .empty-match-lead strong {
        color: var(--vscode-foreground, #0f172a);
      }

      .segmented {
        display: inline-flex;
        flex-wrap: wrap;
        gap: 3px;
        padding: 3px;
        border-radius: 9px;
        background: var(--vscode-sideBar-background, #f8fafc);
        border: 1px solid var(--escurel-border);
        align-self: flex-start;
      }

      .seg-btn {
        border: 1px solid transparent;
        background: transparent;
        color: var(--escurel-muted);
        font-size: 0.83em;
        font-weight: 500;
        padding: 4px 11px;
        border-radius: 6px;
      }

      .seg-btn[aria-pressed='true'] {
        background: var(--vscode-editor-background, #ffffff);
        border-color: var(--escurel-border);
        color: var(--vscode-foreground, #0f172a);
        font-weight: 600;
        box-shadow: 0 1px 2px color-mix(in srgb, #0f172a 7%, transparent);
      }

      .spotlight-input {
        width: 100%;
      }

      .pill-row {
        display: flex;
        flex-wrap: wrap;
        gap: 5px;
      }

      .helper-note {
        font-size: 0.83em;
        color: var(--escurel-muted);
        margin: 0;
      }

      .loading-card {
        padding: 12px 14px;
        border-radius: 10px;
        border: 1px dashed var(--escurel-border);
        font-size: 0.87em;
        color: var(--escurel-muted);
      }

      .create-grid {
        display: grid;
        grid-template-columns: minmax(170px, 220px) minmax(0, 1fr);
        gap: 10px;
      }

      .create-grid .full-row {
        grid-column: 1 / -1;
      }

      .create-grid input[type='text'],
      .create-grid select,
      .create-grid textarea {
        width: 100%;
      }

      .inline-preview-backdrop {
        position: fixed;
        inset: 0;
        background: color-mix(in srgb, var(--vscode-foreground, #0f172a) 28%, transparent);
        display: flex;
        align-items: center;
        justify-content: center;
        padding: 20px;
        z-index: 40;
      }

      .inline-preview-card {
        width: min(640px, 100%);
        max-height: min(76vh, 620px);
        background: var(--vscode-editor-background, #ffffff);
        border: 1px solid var(--escurel-border);
        border-radius: 12px;
        box-shadow: 0 18px 48px color-mix(in srgb, var(--vscode-foreground, #0f172a) 18%, transparent);
        display: flex;
        flex-direction: column;
        overflow: hidden;
      }

      .inline-preview-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
        padding: 12px 16px;
        border-bottom: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
      }

      .inline-preview-body {
        padding: 14px 16px;
        overflow: auto;
        display: flex;
        flex-direction: column;
        gap: 10px;
      }

      .inline-preview-pre {
        margin: 0;
        font-size: 0.88em;
        line-height: 1.5;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
      }

      /* ── Event Log Rows ── */
      .filter-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }

      .rows {
        display: flex;
        flex-direction: column;
        gap: 10px;
        width: 100%;
        max-width: 960px;
        margin-inline: auto;
      }

      .event-card {
        border: 1px solid var(--escurel-border);
        border-radius: 8px;
        padding: 10px 12px;
        display: flex;
        flex-direction: column;
        gap: 6px;
        background: var(--vscode-editor-background, #ffffff);
      }

      .event-top {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
      }

      .event-title {
        font-weight: 600;
      }

      .event-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        margin-top: 2px;
      }

      details.event-details > summary {
        cursor: pointer;
        font-size: 0.82em;
        color: var(--escurel-muted);
      }

      details.event-details .details-grid {
        margin-top: 6px;
        font-size: 0.82em;
        color: var(--escurel-muted);
        display: flex;
        flex-direction: column;
        gap: 3px;
        overflow-wrap: anywhere;
      }

      .event-raw > summary {
        cursor: pointer;
        font-size: 0.84em;
        color: var(--escurel-muted);
      }

      .event-raw > pre {
        margin: 6px 0 0;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        font-size: 0.84em;
      }

      .empty-state {
        padding: 28px 16px;
        text-align: center;
        color: var(--escurel-muted);
        border: 1px dashed var(--escurel-border);
        border-radius: 10px;
      }

      .empty-state-margin {
        margin: 16px;
      }

      button {
        font: inherit;
        padding: 5px 11px;
        border-radius: 7px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-button-secondaryBackground);
        color: var(--vscode-button-secondaryForeground);
        cursor: pointer;
      }

      button.primary {
        background: var(--vscode-button-background, #0b6b63);
        color: var(--vscode-button-foreground, #ffffff);
        border-color: transparent;
        font-weight: 500;
      }

      button.ghost {
        background: transparent;
        border-color: transparent;
        color: var(--vscode-textLink-foreground, #0b6b63);
        padding: 4px 8px;
      }

      button.ghost:hover {
        background: color-mix(in srgb, #0b6b63 8%, transparent);
      }

      button.link {
        background: none;
        border: none;
        padding: 0;
        color: var(--vscode-textLink-foreground, #0b6b63);
        text-decoration: underline;
        font-weight: 500;
      }

      button.btn-delete {
        background: transparent;
        border-color: var(--escurel-border);
        color: var(--escurel-muted);
        font-size: 0.84em;
        padding: 3px 9px;
      }

      button.btn-delete:hover:not(:disabled) {
        color: var(--vscode-errorForeground, #b91c1c);
        border-color: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 45%, transparent);
        background: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 8%, transparent);
      }

      .detail-header-actions {
        display: flex;
        align-items: center;
        gap: 8px;
        flex: none;
      }

      button:disabled {
        opacity: 0.55;
        cursor: not-allowed;
      }

      @container (max-width: 780px) {
        .triage-split {
          grid-template-columns: 1fr;
          grid-template-rows: minmax(150px, 34%) minmax(0, 1fr);
        }
        .queue-pane {
          border-right: 0;
          border-bottom: 1px solid var(--escurel-border);
        }
        .detail-pane {
          padding: 14px 14px 20px;
        }
        .match-row {
          flex-wrap: wrap;
        }
        .create-grid {
          grid-template-columns: 1fr;
        }
      }

      /* ── Unified Inbox: Top Filter Pills, Stack Mode, Undo Bar, Outbox Banner ── */
      .inbox-top-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        padding: 8px 14px;
        border-bottom: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        flex: none;
      }

      .inbox-filter-pills {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 5px;
      }

      .stack-launch-btn {
        font-size: 0.84em;
        font-weight: 600;
        padding: 4px 11px;
        border-radius: 999px;
        border-color: color-mix(in srgb, #0b6b63 38%, transparent);
        color: #084c46;
        background: color-mix(in srgb, #0b6b63 9%, transparent);
      }

      .stack-launch-btn:hover {
        background: color-mix(in srgb, #0b6b63 16%, transparent);
      }

      .outbox-banner {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        margin: 8px 14px 0;
        padding: 7px 11px;
        border-radius: 8px;
        border: 1px solid color-mix(in srgb, #b45309 38%, transparent);
        background: #fffbeb;
        color: #92400e;
        font-size: 0.86em;
        flex: none;
      }

      .outbox-banner-text {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        min-width: 0;
      }

      .group-count-badge {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        min-width: 18px;
        height: 18px;
        padding: 0 5px;
        border-radius: 999px;
        font-size: 0.72em;
        font-weight: 700;
        font-variant-numeric: tabular-nums;
        background: color-mix(in srgb, #0b6b63 14%, transparent);
        color: #084c46;
        flex: none;
      }

      .draft-row-tag {
        display: inline-flex;
        align-items: center;
        padding: 0 6px;
        border-radius: 999px;
        font-size: 0.7em;
        font-weight: 700;
        border: 1px solid color-mix(in srgb, #0b6b63 32%, transparent);
        background: #e6f4f1;
        color: #084c46;
        flex: none;
      }

      .undo-bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
        padding: 9px 14px;
        border-radius: 8px;
        background: #0f172a;
        color: #f8fafc;
        font-size: 0.88em;
        margin: 8px 14px 0;
        flex: none;
      }

      .undo-bar button {
        background: #ffffff;
        color: #0f172a;
        border-color: transparent;
        font-weight: 600;
        padding: 3px 10px;
      }

      .stack-shell {
        flex: 1;
        min-height: 0;
        overflow-y: auto;
        padding: 16px 20px 28px;
        display: flex;
        flex-direction: column;
        gap: 14px;
        max-width: 820px;
        width: 100%;
        margin-inline: auto;
        box-sizing: border-box;
      }

      .stack-header {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
      }

      .stack-progress-track {
        width: 100%;
        height: 6px;
        border-radius: 999px;
        background: var(--vscode-sideBar-background, #e2e8f0);
        overflow: hidden;
      }

      .stack-progress-fill {
        height: 100%;
        background: #0b6b63;
        transition: width 160ms ease;
      }

      .stack-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        padding-top: 8px;
        border-top: 1px solid var(--escurel-border);
      }

      .stack-shortcuts {
        font-size: 0.8em;
        color: var(--escurel-muted);
      }

      .stack-shortcuts kbd {
        display: inline-block;
        padding: 1px 5px;
        border-radius: 4px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        font-family: ui-monospace, SFMono-Regular, monospace;
        font-size: 0.92em;
        margin: 0 2px;
      }

      .stack-complete {
        border: 1px solid var(--escurel-border);
        border-radius: 12px;
        padding: 28px 20px;
        text-align: center;
        background: var(--vscode-sideBar-background, #f8fafc);
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: 10px;
      }
    `]}connectedCallback(){super.connectedCallback(),this.isConnectedLive=!0,window.addEventListener("keydown",this.onWindowKeydown)}disconnectedCallback(){this.isConnectedLive=!1,window.removeEventListener("keydown",this.onWindowKeydown),this.decisionQueue.flushNow(),this.spotlightTimer&&(clearTimeout(this.spotlightTimer),this.spotlightTimer=void 0),this.harnessPollTimer&&(clearInterval(this.harnessPollTimer),this.harnessPollTimer=void 0),this.copiedTimer&&(clearTimeout(this.copiedTimer),this.copiedTimer=void 0),super.disconnectedCallback()}willUpdate(e){if(e.has("holdMs")&&this.decisionQueue.size===0&&(this.decisionQueue=this.createDecisionQueue()),e.has("initialDraftId")&&this.initialDraftId){let t=this.initialDraftId.trim();t&&(this.tab="inbox",this.stackMode=!1,this.inboxFilter==="captures"&&(this.inboxFilter="all"),this.selectedDraftId=t,this.selectedEventId=void 0)}}updated(e){if(e.has("pushActive")&&(this.pushActive?this.stopHarnessPolling():this.hasActiveHarnessTriage()&&this.startHarnessPolling()),e.has("transport")&&this.transport&&this.transport!==this.lastTransport&&(this.lastTransport=this.transport,queueMicrotask(()=>void this.refresh())),e.has("initialEventId")&&this.initialEventId&&this.selectEventById(this.initialEventId),e.has("initialDraftId")&&this.initialDraftId){let t=this.initialDraftId.trim();t&&this.ensureDraftDiff(t)}}notifyPushEvent(e){if(!this.transport)return;let t=e?.label_skill??"";if(t==="escurel:run"||t==="escurel:triage-helper"){this.hasActiveHarnessTriage()&&this.pollHarnessStates(),this.tab==="log"&&this.loadEventLog(!1);return}if(this.loading){this.pendingPushRefresh=!0;return}this.refresh()}selectEventById(e){let t=e.trim();t&&(this.tab="inbox",this.stackMode=!1,this.initialEventId=t,this.inboxFilter=this.inboxFilter==="approvals"?"all":this.inboxFilter,this.queueFilter="all",this.selectedDraftId=void 0,this.visibleInboxEvents.some(i=>i.event_id===t)?this.selectEvent(t):this.selectedEventId=t)}selectDraftById(e){let t=e.trim();t&&(this.tab="inbox",this.stackMode=!1,this.initialDraftId=t,this.inboxFilter==="captures"&&(this.inboxFilter="all"),this.selectedDraftId=t,this.selectedEventId=void 0,this.ensureDraftDiff(t))}reportError(e){this.errorMessage=e}get visibleInboxEvents(){return this.inbox.events.filter(e=>!Fn(e))}get visibleDrafts(){let e=new Set(this.heldDecisions.map(t=>t.id));return this.drafts.filter(t=>!e.has(t.draft_id))}get groupedCaptures(){return In(this.visibleInboxEvents)}get filteredGroups(){let e=this.groupedCaptures;return this.queueFilter==="unassigned"?e.filter(t=>t.events.some(i=>!i.instance_page_id)):this.queueFilter==="assigned"?e.filter(t=>t.events.every(i=>!!i.instance_page_id)):e}get filteredQueueEvents(){return this.filteredGroups.map(e=>e.events[0])}get selectedDraft(){let e=this.visibleDrafts;if(e.length){if(this.selectedDraftId){let t=e.find(i=>i.draft_id===this.selectedDraftId);if(t)return t}if(this.inboxFilter==="approvals"||this.inboxFilter==="all"&&!this.selectedEventId&&this.filteredGroups.length===0)return e[0]}}get selectedGroup(){let e=this.filteredGroups;if(e.length){if(this.selectedEventId){let t=e.find(i=>i.eventIds.includes(this.selectedEventId));if(t)return t}return e[0]}}get selectedEvent(){return this.selectedGroup?.events[0]}get currentStackDraft(){let e=new Map(this.visibleDrafts.map(t=>[t.draft_id,t]));for(let t of this.stackQueueIds){let i=e.get(t);if(i)return i}}get userSkills(){return this.skills.filter(e=>!Nt(e.id))}get writableSkills(){return this.skills.filter(Ll)}async refresh(){if(this.transport){this.loading=!0,this.errorMessage="",this.candidatesByEvent={},this.ingestDocByEvent={};try{let[e,t,i]=await Promise.all([this.transport.listRuntimes?this.transport.listRuntimes().catch(()=>({runtimes:[]})):Promise.resolve({runtimes:[]}),this.transport.listSkills?this.transport.listSkills().catch(()=>[]):Promise.resolve([]),this.transport.listTools?this.transport.listTools().catch(()=>[]):Promise.resolve([]),this.loadInbox(!1),this.tab==="log"?this.loadEventLog(!1):Promise.resolve()]);if(this.runtimes=e.runtimes??[],this.skills=t??[],this.canDismiss=i.includes("dismiss_event"),this.canListDrafts=!!this.transport.listDrafts&&(i.length===0||i.includes("list_drafts")),this.canListDrafts?await this.loadDrafts():this.drafts=[],this.syncSelection(),this.syncHarnessStatesFromInbox(),this.selectedDraft)this.ensureDraftDiff(this.selectedDraft.draft_id);else{let s=this.selectedEvent;s&&(this.syncCreateFormForEvent(s),s.instance_page_id?this.ensureTitleForPage(s.instance_page_id):this.ensureCandidates(s))}this.prefetchCandidates(),this.emitCountsChanged()}catch(e){this.errorMessage=e instanceof Error?e.message:String(e)}finally{this.loading=!1,this.pendingPushRefresh&&(this.pendingPushRefresh=!1,queueMicrotask(()=>void this.refresh()))}}}async loadDrafts(){if(this.transport?.listDrafts)try{let t=(await this.transport.listDrafts()??[]).filter(i=>!i.status||i.status==="open");this.drafts=t}catch{}}async ensureDraftDiff(e){if(!(!this.transport?.diffDraft||!e)&&!(this.draftDiffsById[e]||this.draftDiffErrorsById[e]))try{let t=await this.transport.diffDraft(e);this.draftDiffsById={...this.draftDiffsById,[e]:t}}catch(t){this.draftDiffErrorsById={...this.draftDiffErrorsById,[e]:Z(t)}}}selectDraft(e){this.selectedDraftId=e,this.selectedEventId=void 0,this.ensureDraftDiff(e)}async decideDraftDirect(e,t,i){if(!this.transport||this.decidingDraftId)return;let s=$e(e).headline;this.decidingDraftId=e.draft_id,this.decidingDraftAction=t,this.errorMessage="";try{if((t==="approve"?await this.transport.promoteDraft(e.draft_id,i?{content:i}:void 0):await this.transport.discardDraft(e.draft_id))?.ok===!1)throw new Error(`The draft could not be ${t==="approve"?"approved":"discarded"}.`);this.drafts=this.drafts.filter(d=>d.draft_id!==e.draft_id),this.statusMessage=`${t==="approve"?"Approved":"Discarded"}: ${s}`,this.statusOpenPageId=void 0,this.syncSelection(),this.emitCountsChanged()}catch(a){this.errorMessage=Z(a)}finally{this.decidingDraftId=void 0,this.decidingDraftAction=void 0}}startReviewStack(){let e=this.visibleDrafts.map(t=>t.draft_id);e.length&&(this.stackQueueIds=e,this.stackSkippedIds=[],this.stackTotal=e.length,this.stackMode=!0,this.tab="inbox",this.ensureDraftDiff(e[0]))}decideDraftInStack(e,t,i){let s=$e(e).headline;this.stackQueueIds=this.stackQueueIds.filter(d=>d!==e.draft_id),this.stackSkippedIds=this.stackSkippedIds.filter(d=>d!==e.draft_id),this.lastHeldId=e.draft_id,this.decisionQueue.enqueue(e.draft_id,{draft:e,action:t,...i?{editedContent:i}:{},title:s},async()=>{if(!this.transport)return;if((t==="approve"?await this.transport.promoteDraft(e.draft_id,i?{content:i}:void 0):await this.transport.discardDraft(e.draft_id))?.ok===!1)throw new Error(`The draft could not be ${t==="approve"?"approved":"discarded"}.`)});let a=this.currentStackDraft;a&&this.ensureDraftDiff(a.draft_id)}skipCurrentStackDraft(){let e=this.currentStackDraft;if(!e)return;let t=this.stackQueueIds.filter(s=>s!==e.draft_id);this.stackQueueIds=t,this.stackSkippedIds.includes(e.draft_id)||(this.stackSkippedIds=[...this.stackSkippedIds,e.draft_id]);let i=this.currentStackDraft;i&&this.ensureDraftDiff(i.draft_id)}undoLastDecision(){let e=this.lastHeldId??this.heldDecisions[this.heldDecisions.length-1]?.id;!e||!this.decisionQueue.undo(e)||(this.stackMode?this.stackQueueIds=[e,...this.stackQueueIds.filter(i=>i!==e)]:this.selectedDraftId=e,this.ensureDraftDiff(e))}syncSelection(){let e=this.visibleDrafts;if(this.initialDraftId&&e.some(s=>s.draft_id===this.initialDraftId)){this.selectedDraftId=this.initialDraftId,this.selectedEventId=void 0,this.inboxFilter==="captures"&&(this.inboxFilter="all");return}if(this.selectedDraftId&&e.some(s=>s.draft_id===this.selectedDraftId))return;this.selectedDraftId=void 0;let t=this.visibleInboxEvents;if(this.initialEventId&&t.some(s=>s.event_id===this.initialEventId)){this.selectedEventId=this.initialEventId;return}if(this.selectedEventId&&t.some(s=>s.event_id===this.selectedEventId))return;let i=t.find(s=>!s.instance_page_id);this.selectedEventId=i?.event_id??t[0]?.event_id,!this.selectedEventId&&e.length>0&&this.inboxFilter!=="captures"&&(this.selectedDraftId=e[0].draft_id)}syncHarnessStatesFromInbox(){let e=!1,t={...this.harnessTriageByEvent};for(let i of this.inbox.events){let s=Fn(i);if(s){if(!t[s]){let a=i.provenance?.manual;t[s]={helperEventId:i.event_id,...i.run_id?{runId:i.run_id}:{},mode:a?.mode==="run"?"run":"plan",...a?.harness?{harness:a.harness}:{},status:i.status==="processed"?"completed":"queued",steps:[],suggestedCandidates:[]}}(t[s].status==="queued"||t[s].status==="running")&&(e=!0,this.harnessPollStartedAt.has(s)||this.harnessPollStartedAt.set(s,Date.now()))}}this.harnessTriageByEvent=t,e&&(this.startHarnessPolling(),this.pollHarnessStates())}async loadRows(e,t,i){let s=await i(t?e.cursor:void 0),a=new Map((t?e.events:[]).map(l=>[l.event_id,l])),d=l=>(l.events??[]).forEach(p=>a.set(p.event_id,p));for(d(s);!t&&a.size<e.events.length&&s.has_more&&s.next_cursor;)s=await i(s.next_cursor),d(s);return{events:[...a.values()],...s.next_cursor?{cursor:s.next_cursor}:{},hasMore:!!(s.has_more&&s.next_cursor)}}emitCountsChanged(){let e=In(this.visibleInboxEvents.filter(i=>!i.instance_page_id)).length,t=this.visibleDrafts.length;this.dispatchEvent(new CustomEvent("escurel-counts-changed",{detail:{inbox:e+t,drafts:t,captures:e},bubbles:!0,composed:!0}))}async loadInbox(e){if(!this.transport?.listInbox)return;let t=e?this.diagnostics:void 0;this.inbox=await this.loadRows(this.inbox,e,async i=>{let s=await this.transport.listInbox({include_diagnostics:!0,limit:50,...i?{cursor:i}:{}});return s.diagnostics&&(t={...s.diagnostics,events:{...t?.events,...s.diagnostics.events}}),s}),this.diagnostics=t,this.emitCountsChanged()}async loadEventLog(e){if(!this.transport?.listEvents)return;let t=this.logLabelFilter.trim()||"escurel:run",i=t===this.logLabel?this.log:{events:[],hasMore:!1},s=await this.loadRows(i,e,a=>this.transport.listEvents({label_skill:t,newest_first:!0,include_system:!0,limit:50,...a?{cursor:a}:{}}));this.logLabel=t,this.log=s}async ensureTitleForPage(e){if(!(!e||this.resolvedTitlesByPage[e]||!this.transport?.expand))try{let t=await this.transport.expand(e),i=qe(e,t.frontmatter,t.page?.slug);this.resolvedTitlesByPage={...this.resolvedTitlesByPage,[e]:{title:i,skill:t.page?.skill??e.split("/")[2]??""}}}catch{}}async findCandidatesForEvent(e){let t=this.transport;if(!t)return[];let i=[],s=Mn(`${e.title??""}
${e.body??""}`).slice(0,4);if(s.length&&t.resolve){let v=await Promise.all(s.map(async f=>{try{let x=await t.resolve(`[[${f}]]`);return!x.exists||!x.page?.page_id?null:{pageId:x.page.page_id,title:qe(x.page.page_id,void 0,x.page.slug),skill:x.page.skill}}catch{return null}}));for(let f of v)f&&i.push(f)}let a,d=so(e);if(d){let v,f=e.label_skill||"document";if(t.expand)try{let x=await t.expand(d);v=qe(d,x.frontmatter,x.page?.slug),f=x.page?.skill??f}catch{}v&&(a={pageId:d,title:v,skill:f},this.ingestDocByEvent={...this.ingestDocByEvent,[e.event_id]:a},this.resolvedTitlesByPage={...this.resolvedTitlesByPage,[d]:{title:v,skill:f}})}let l=[],p=io(e);if(p&&t.search)try{l=(await t.search(p,{k:8,page_kind:"instance"}))?.hits??[]}catch{l=[]}let h=oo(e,l,{wikilinkPages:i,...a?{ingestDoc:a}:{}}),u={};for(let v of h)this.resolvedTitlesByPage[v.pageId]||(u[v.pageId]={title:v.title,skill:v.skill});return Object.keys(u).length&&(this.resolvedTitlesByPage={...this.resolvedTitlesByPage,...u}),h}async ensureCandidates(e){if(!this.transport||e.instance_page_id||this.candidatesByEvent[e.event_id]!==void 0||this.candidatesLoadingByEvent[e.event_id])return;let t=(this.candidateReqSeq.get(e.event_id)??0)+1;this.candidateReqSeq.set(e.event_id,t),this.candidatesLoadingByEvent={...this.candidatesLoadingByEvent,[e.event_id]:!0};try{let i=await this.findCandidatesForEvent(e);if(this.candidateReqSeq.get(e.event_id)!==t)return;this.candidatesByEvent={...this.candidatesByEvent,[e.event_id]:i}}finally{this.candidateReqSeq.get(e.event_id)===t&&(this.candidatesLoadingByEvent={...this.candidatesLoadingByEvent,[e.event_id]:!1})}}async prefetchCandidates(){let e=this.visibleInboxEvents.filter(s=>!s.instance_page_id&&this.candidatesByEvent[s.event_id]===void 0).slice(0,Fl),t=0,i=async()=>{for(;this.isConnectedLive&&t<e.length;){let s=e[t++];await this.ensureCandidates(s)}};await Promise.all(Array.from({length:Math.min(Dl,e.length)},()=>i()))}selectEvent(e){if(this.selectedEventId===e&&!this.selectedDraftId)return;this.selectedDraftId=void 0,this.selectedEventId=e,this.confirmDismissId=void 0,this.spotlightQuery="",this.spotlightSkill="",this.spotlightResults=[],this.spotlightTouched=!1,this.copiedForEvent=void 0;let t=this.visibleInboxEvents.find(i=>i.event_id===e);t&&(this.syncCreateFormForEvent(t),t.instance_page_id?this.ensureTitleForPage(t.instance_page_id):this.ensureCandidates(t))}onQueueKey(e){if(e.key!=="ArrowDown"&&e.key!=="ArrowUp")return;let t=this.filteredQueueEvents;if(!t.length)return;let i=Math.max(0,t.findIndex(d=>d.event_id===this.selectedEvent?.event_id)),s=e.key==="ArrowDown"?Math.min(t.length-1,i+1):Math.max(0,i-1),a=t[s];a&&(e.preventDefault(),this.selectEvent(a.event_id),this.updateComplete.then(()=>{this.renderRoot.querySelector(`.inbox-row[data-event-id="${CSS.escape(a.event_id)}"]`)?.focus()}))}syncCreateFormForEvent(e){if(this.createInitEventId===e.event_id)return;this.createInitEventId=e.event_id;let t=this.writableSkills,i=t.find(a=>a.id===e.label_skill)??t.find(a=>a.id==="note")??t[0];this.createSkillId=i?.id??"",this.createTitle=e.title?.trim()??"",this.createNotes=ft(e,400);let s={};for(let a of i?.fields??[])a.required&&a.kind==="enum"&&a.values?.length&&(s[a.name]=a.values[0]);this.createFields=s}onCreateSkillChange(e){this.createSkillId=e;let t=this.writableSkills.find(s=>s.id===e),i={};for(let s of t?.fields??[])s.required&&s.kind==="enum"&&s.values?.length&&(i[s.name]=this.createFields[s.name]||s.values[0]);this.createFields=i}scheduleSpotlightSearch(){if(this.spotlightTimer&&clearTimeout(this.spotlightTimer),this.spotlightTouched=!0,!this.spotlightQuery.trim()&&!this.spotlightSkill){this.spotlightResults=[],this.spotlightLoading=!1;return}this.spotlightTimer=setTimeout(()=>{this.runSpotlightSearch()},200)}async runSpotlightSearch(){if(!this.transport)return;let e=++this.spotlightReqSeq,t=this.spotlightQuery.trim(),i=this.spotlightSkill;this.spotlightLoading=!0;try{let s=[];if(t&&this.transport.search?s=((await this.transport.search(t,{k:10,page_kind:"instance",...i?{skill:i}:{}}))?.hits??[]).filter(d=>d.page_kind!=="skill"&&!Nt(d.skill)).reduce((d,l)=>(d.some(p=>p.pageId===l.page_id)||d.push({pageId:l.page_id,title:qe(l.page_id,l.frontmatter_excerpt,l.slug),skill:l.skill,snippet:(l.snippet??"").replace(/\s+/g," ").trim()}),d),[]):i&&this.transport.listInstances&&(s=((await this.transport.listInstances(i))?.instances??[]).slice(0,20).map(d=>({pageId:d.page_id,title:qe(d.page_id,d.frontmatter),skill:d.skill||i,snippet:typeof d.frontmatter?.summary=="string"?d.frontmatter.summary.trim():""}))),e!==this.spotlightReqSeq)return;this.spotlightResults=s}catch{if(e!==this.spotlightReqSeq)return;this.spotlightResults=[]}finally{e===this.spotlightReqSeq&&(this.spotlightLoading=!1)}}async guard(e){this.errorMessage="";try{await e()}catch(t){this.errorMessage=Z(t)}}async switchTab(e){this.tab=e,e==="log"&&await this.guard(()=>this.loadEventLog(!1))}onTabKey(e){let t=this.tab==="inbox"?"log":"inbox",i={ArrowRight:t,ArrowLeft:t,Home:"inbox",End:"log"}[e.key];i&&(e.preventDefault(),this.switchTab(i),this.updateComplete.then(()=>this.renderRoot.querySelector(`#tab-${i}`)?.focus()))}async assignTarget(e,t,i){let s=t.trim();if(!s){this.errorMessage="Choose a record before assigning.";return}if(!this.transport?.assignEvent){this.errorMessage="This transport does not support assign_event.";return}let a=this.groupedCaptures.find(l=>l.eventIds.includes(e)),d=a?a.eventIds:[e];this.assigningId=e,this.errorMessage="";try{let l=await Promise.allSettled(d.map(x=>this.transport.assignEvent(x,s))),p=l.filter(x=>x.status==="fulfilled").length,h=l.filter(x=>x.status==="rejected").map(x=>Z(x.reason));if(p===0){this.errorMessage=h[0]||"Could not assign event.";return}for(let x of d){let y=this.harnessTriageByEvent[x];y?.helperEventId&&this.transport.assignEvent(y.helperEventId,s).catch(()=>{})}this.lastCaptured=void 0;let u=i||this.resolveTargetLabel(s);h.length>0?(this.errorMessage=`Assigned ${p} of ${d.length}; ${h.length} failed: ${h[0]}`,this.statusMessage=""):this.statusMessage=d.length>1?`Assigned ${p} events to ${u}.`:`Assigned to ${u}.`,this.statusOpenPageId=s;let v={...this.assignDrafts};for(let x of d)v[x]="";this.assignDrafts=v,await this.loadInbox(!1);let f=this.visibleInboxEvents.find(x=>!x.instance_page_id&&!d.includes(x.event_id));this.selectedEventId=f?.event_id??this.visibleInboxEvents[0]?.event_id,f&&(this.syncCreateFormForEvent(f),this.ensureCandidates(f))}catch(l){this.errorMessage=l instanceof Error?l.message:String(l)}finally{this.assigningId=void 0}}async dismissInboxEvent(e){if(!this.transport?.dismissEvent){this.errorMessage="This transport does not support dismiss_event.";return}let t=this.groupedCaptures.find(s=>s.eventIds.includes(e.event_id)),i=t?t.eventIds:[e.event_id];this.dismissingId=e.event_id,this.errorMessage="";try{let s=await Promise.allSettled(i.map(p=>this.transport.dismissEvent(p))),a=s.filter(p=>p.status==="fulfilled").length,d=s.filter(p=>p.status==="rejected").map(p=>Z(p.reason));if(this.confirmDismissId=void 0,a===0){this.errorMessage=d[0]||"Could not dismiss event.";return}for(let p of i){let h=this.harnessTriageByEvent[p];h?.helperEventId&&this.transport.dismissEvent(h.helperEventId).catch(()=>{})}d.length>0?(this.errorMessage=`Dismissed ${a} of ${i.length}; ${d.length} failed: ${d[0]}`,this.statusMessage=""):this.statusMessage=i.length>1?`Dismissed ${a} events from "${e.title||e.event_id}".`:`Dismissed "${e.title||e.event_id}".`,this.statusOpenPageId=void 0,this.lastCaptured=void 0,await this.loadInbox(!1);let l=this.visibleInboxEvents.find(p=>!p.instance_page_id&&!i.includes(p.event_id));this.selectedEventId=l?.event_id??this.visibleInboxEvents[0]?.event_id,l&&(this.syncCreateFormForEvent(l),this.ensureCandidates(l))}catch(s){this.errorMessage=s instanceof Error?s.message:String(s),this.confirmDismissId=void 0}finally{this.dismissingId=void 0}}async createAndAssign(e){if(!this.transport?.updatePage||!this.transport?.assignEvent){this.errorMessage="This transport does not support creating and assigning records.";return}let t=this.writableSkills.find(s=>s.id===this.createSkillId);if(!t){this.errorMessage="Choose a writable skill first.";return}let i=this.createTitle.trim();if(!i){this.errorMessage="Enter a title for the new record.";return}this.creating=!0,this.errorMessage="";try{let s=this.ingestDocByEvent[e.event_id]?.pageId,a=uo(t,{title:i,summary:this.createNotes,fieldValues:this.createFields,event:e,...s?{linkedDocPageId:s}:{}});await this.transport.updatePage(a.pageId,a.content,""),this.resolvedTitlesByPage={...this.resolvedTitlesByPage,[a.pageId]:{title:i,skill:t.id}},this.candidatesByEvent={},await this.assignTarget(e.event_id,a.pageId,i)}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}finally{this.creating=!1}}async askHarnessToTriage(e){if(!this.transport?.captureEvent){this.errorMessage="This transport does not support capture_event.";return}let t=this.skills.find(i=>i.id===e.label_skill&&!Nt(i.id))?.id||this.userSkills[0]?.id||e.label_skill;if(!t){this.errorMessage="No skill available to run a triage harness.";return}this.harnessStartingFor=e.event_id,this.errorMessage="";try{let i=this.skills.find(h=>h.id===t),s=te(i,this.triageTargetSelection,this.runtimes);if(s.ctaMode==="disabled"){this.errorMessage=s.detail||s.summary;return}let a=this.ingestDocByEvent[e.event_id]?.pageId,d=lo(e,{skillId:t,mode:this.harnessMode,...this.triageTargetSelection.harness?{harness:this.triageTargetSelection.harness}:{},...this.triageTargetSelection.model?{model:this.triageTargetSelection.model}:{},...this.triageTargetSelection.thinking?{thinking:this.triageTargetSelection.thinking}:{},...this.triageTargetSelection.runnerId?{runnerId:this.triageTargetSelection.runnerId}:{},...s.pinnedRunnerLabel?{runnerLabel:s.pinnedRunnerLabel}:{},...a?{linkedDocPageId:a}:{}}),l=await this.transport.captureEvent(d),p={helperEventId:l.event_id,...l.run_id?{runId:l.run_id}:{},mode:this.harnessMode,...this.triageTargetSelection.harness?{harness:this.triageTargetSelection.harness}:{},status:"queued",steps:[],suggestedCandidates:[]};this.harnessTriageByEvent={...this.harnessTriageByEvent,[e.event_id]:p},this.harnessPollStartedAt.set(e.event_id,Date.now()),this.startHarnessPolling(),this.pollHarnessStates(),this.dispatchEvent(new CustomEvent("escurel-run-triggered",{bubbles:!0,composed:!0,detail:{source:"inbox-triage",eventId:l.event_id,runId:l.run_id}}))}catch(i){this.errorMessage=i instanceof Error?i.message:String(i)}finally{this.harnessStartingFor=void 0}}stopHarnessPolling(){this.harnessPollTimer&&(clearInterval(this.harnessPollTimer),this.harnessPollTimer=void 0)}hasActiveHarnessTriage(){return Object.values(this.harnessTriageByEvent).some(e=>e.status==="queued"||e.status==="running")}startHarnessPolling(){if(this.pushActive){this.stopHarnessPolling();return}this.harnessPollTimer||!this.isConnectedLive||(this.harnessPollTimer=setInterval(()=>{if(this.pushActive){this.stopHarnessPolling();return}this.pollHarnessStates()},Ml))}async pollHarnessStates(){if(!this.transport?.listEvents||!this.isConnectedLive)return;let e=Object.entries(this.harnessTriageByEvent).filter(([,d])=>d.status==="queued"||d.status==="running");if(!e.length){this.harnessPollTimer&&(clearInterval(this.harnessPollTimer),this.harnessPollTimer=void 0);return}let t=Date.now(),i={...this.harnessTriageByEvent},s=!1;for(let[d,l]of e){let p=this.harnessPollStartedAt.get(d)??t;if(!(t-p>po))try{let h=await this.transport.listEvents({root_event_id:l.helperEventId,include_system:!0,limit:50}),u=ao(l.helperEventId,h.events??[],{mode:l.mode,...l.harness?{harness:l.harness}:{},...l.runId?{runId:l.runId}:{}});for(let v of u.suggestedCandidates)if(!v.pageId&&v.wikilink&&this.transport.resolve)try{let f=await this.transport.resolve(`[[${v.wikilink}]]`);f.exists&&f.page?.page_id&&(v.pageId=f.page.page_id,this.resolvedTitlesByPage={...this.resolvedTitlesByPage,[f.page.page_id]:{title:qe(f.page.page_id,void 0,f.page.slug),skill:f.page.skill}})}catch{}i[d]=u,s=!0}catch{}}s&&(this.harnessTriageByEvent=i),!Object.values(i).some(d=>(d.status==="queued"||d.status==="running")&&t-(this.harnessPollStartedAt.get(d.helperEventId)??t)<=po)&&this.harnessPollTimer&&(clearInterval(this.harnessPollTimer),this.harnessPollTimer=void 0)}async copyTriagePrompt(e){let t=this.ingestDocByEvent[e.event_id]?.pageId,i=co(e,t);try{await navigator.clipboard.writeText(i)}catch{}this.copiedForEvent=e.event_id,this.copiedTimer&&clearTimeout(this.copiedTimer),this.copiedTimer=setTimeout(()=>{this.copiedForEvent===e.event_id&&(this.copiedForEvent=void 0)},2500)}emitOpenPage(e){if(this.inlinePreview&&this.transport?.expand){this.openInlinePreview(e);return}this.dispatchEvent(new CustomEvent("escurel-open-page",{detail:{pageId:e},bubbles:!0,composed:!0}))}async openInlinePreview(e){if(this.transport?.expand){this.previewOpen=!0,this.previewLoading=!0,this.previewError="",this.previewPage={pageId:e,title:this.resolveTargetLabel(e),skill:e.split("/")[2]||"record",body:""};try{let t=await this.transport.expand(e),i=t.frontmatter??{},s=qe(e,i,t.page?.slug),a=t.page?.skill??(e.split("/")[2]||"record"),d=typeof i.summary=="string"&&i.summary.trim()?i.summary.trim():void 0,l=(t.body??"").replace(/^---\r?\n[\s\S]*?\r?\n---\r?\n?/,"").trim();this.previewPage={pageId:e,title:s,skill:a,...d?{summary:d}:{},body:l}}catch(t){this.previewError=t instanceof Error?t.message:String(t)}finally{this.previewLoading=!1}}}renderInlinePreview(){if(!this.previewOpen)return c;let e=this.previewPage,t=this.selectedEvent,i=!!(t&&!t.instance_page_id&&e?.pageId&&!this.previewLoading&&!this.previewError);return o`
      <div
        class="inline-preview-backdrop"
        role="dialog"
        aria-modal="true"
        aria-label=${e?.title||"Record preview"}
        @click=${s=>{s.target===s.currentTarget&&(this.previewOpen=!1)}}
      >
        <div class="inline-preview-card" data-inline-preview=${e?.pageId??""}>
          <div class="inline-preview-head">
            <div class="candidate-title-group">
              <span class="candidate-title">${e?.title||"Loading\u2026"}</span>
              ${e?.skill?o`<span class="skill-pill">${this.humanizeSkillLabel(e.skill)}</span>`:c}
            </div>
            <div class="candidate-actions">
              ${i?o`<button
                    type="button"
                    class="primary"
                    data-action="assign-inline-preview"
                    ?disabled=${this.assigningId===t.event_id}
                    @click=${()=>{let s=e.pageId,a=e.title;this.previewOpen=!1,this.assignTarget(t.event_id,s,a)}}
                  >
                    Assign
                  </button>`:c}
              <button
                type="button"
                data-action="close-inline-preview"
                @click=${()=>{this.previewOpen=!1}}
              >
                ← Back
              </button>
            </div>
          </div>
          <div class="inline-preview-body">
            ${this.previewLoading?o`<div class="loading-card">Loading record…</div>`:this.previewError?o`<div class="banner error">${this.previewError}</div>`:o`
                    ${e?.summary?o`<p class="event-body"><strong>${e.summary}</strong></p>`:c}
                    ${e?.body?o`<pre class="inline-preview-pre">${e.body.slice(0,4e3)}</pre>`:o`<p class="helper-note">No body text on this record.</p>`}
                    <span class="row-meta">${e?.pageId}</span>
                  `}
          </div>
        </div>
      </div>
    `}emitOpenRun(e){this.dispatchEvent(new CustomEvent("escurel-open-run",{detail:e,bubbles:!0,composed:!0}))}emitStartRunner(){this.dispatchEvent(new CustomEvent("escurel-start-runner",{bubbles:!0,composed:!0}))}diagTone(e){return e==="eligible"||e==="ready"||e==="processed"?"ok":e==="claimed"?"accent":e==="incomplete"||e==="unavailable"||e==="awaiting_assignment"||e==="queued"?"warn":e==="requirements_unmet"||e==="rejected"||e==="error"||e==="dead_letter"?"bad":"accent"}humanizeSkillLabel(e){return e.replace(/[_-]+/g," ").replace(/\b\w/g,t=>t.toUpperCase())}async triggerAssignedEvent(e,t){if(!this.transport?.captureEvent){this.errorMessage="This transport does not support triggering runs.";return}let i=(e.label_skill??"").trim();if(!i||i.startsWith("escurel:")){this.errorMessage="This event does not have a runnable skill.";return}let s=`${e.event_id}:${t}`;if(this.triggeringEventKey)return;let a=this.skills.find(l=>l.id===i),d=te(a,this.assignedTargetSelection,this.runtimes);if(d.ctaMode==="disabled"){this.errorMessage=d.detail||d.summary;return}this.triggeringEventKey=s,this.errorMessage="";try{let l=ot({skill:i,...e.instance_page_id?{pageId:e.instance_page_id}:{},mode:t,...this.assignedTargetSelection.harness?{harness:this.assignedTargetSelection.harness}:{},...this.assignedTargetSelection.model?{model:this.assignedTargetSelection.model}:{},...this.assignedTargetSelection.thinking?{thinking:this.assignedTargetSelection.thinking}:{},...this.assignedTargetSelection.runnerId?{runnerId:this.assignedTargetSelection.runnerId}:{},...d.pinnedRunnerLabel?{runnerLabel:d.pinnedRunnerLabel}:{},title:e.title?.trim()||`${this.humanizeSkillLabel(i)}`,body:e.body?.trim()||`Triggered from inbox event ${e.event_id}.`,extraProvenance:{triggered_from_event_id:e.event_id}}),p=await this.transport.captureEvent(l);this.triggeredRunByEvent={...this.triggeredRunByEvent,[e.event_id]:{eventId:p.event_id,...p.run_id?{runId:p.run_id}:{},mode:t}},this.lastCaptured={eventId:p.event_id,...p.run_id?{runId:p.run_id}:{}},this.statusMessage=`${t==="plan"?"Plan":"Run"} queued (${p.event_id}).`,this.dispatchEvent(new CustomEvent("escurel-run-triggered",{bubbles:!0,composed:!0,detail:{source:"inbox-assigned",eventId:p.event_id,runId:p.run_id}})),this.statusOpenPageId=e.instance_page_id??void 0,this.emitCountsChanged(),await this.loadInbox(!1)}catch(l){this.errorMessage=l instanceof Error?l.message:String(l)}finally{this.triggeringEventKey=""}}humanizeStatus(e,t,i){let s=t?.state??"";return e.status==="processed"||s==="processed"?{label:"Processed",tone:"ok"}:s==="claimed"?{label:"Agent working",tone:"accent",hint:"Agent working on this now\u2026"}:s==="recovering"?{label:"Recovering",tone:"warn",hint:t?.reason||"Server recently restarted; waiting for the claim recovery window before picking up pre-restart events."}:s==="dead_letter"||s==="error"||s==="rejected"?{label:"Failed",tone:"bad",...t?.reason?{hint:t.reason}:{}}:!e.instance_page_id&&!e.run_id?i?.hasSuggestedCandidate?{label:"Match suggested",tone:"teal"}:{label:"Needs assignment",tone:"warn"}:s==="eligible"||s==="ready"?{label:"Ready",tone:"ok"}:s==="incomplete"?{label:"Incomplete",tone:"warn",hint:"Waiting for an eligible runner."}:s==="requirements_unmet"||s==="unavailable"?{label:"Paused",tone:"warn",hint:"Paused \u2014 start the local runner to process this item."}:{label:e.status==="inbox"?"Waiting":e.status,tone:this.diagTone(s||e.status)}}resolveTargetLabel(e){let t=this.resolvedTitlesByPage[e];return t?t.title:qe(e)}async openWikilink(e){if(this.transport?.resolve)try{let i=(await this.transport.resolve(e))?.page?.page_id;if(i){this.emitOpenPage(i);return}}catch{}this.dispatchEvent(new CustomEvent("escurel-wikilink",{detail:e,bubbles:!0,composed:!0}))}renderHarnessCard(e){let t=this.harnessTriageByEvent[e.event_id];if(!t)return c;let i=t.status==="queued"||t.status==="running",s=t.status==="failed",a=s&&/not logged in|\/login/i.test(t.summary??"");return o`
      <section
        class=${`harness-card ${s?"failed":""}`}
        data-harness-triage=${e.event_id}
      >
        <div class="candidate-head">
          <span class="section-label">
            ${i?"Harness triaging\u2026":s?"Harness triage failed":"Harness recommendation"}
          </span>
          <div class="candidate-actions">
            ${t.harness?o`<span class="skill-pill">${t.harness}</span>`:c}
            <button
              type="button"
              class="ghost"
              data-open-run=${t.runId??t.helperEventId}
              @click=${()=>this.emitOpenRun({eventId:t.helperEventId,...t.runId?{runId:t.runId}:{}})}
            >
              Open run →
            </button>
          </div>
        </div>
        ${s?o`
              ${t.summary?o`<p class="harness-error-msg">${t.summary}</p>`:c}
              ${a?o`<p class="helper-note">
                    Authenticate this harness CLI (for example, run <code>claude /login</code> in your terminal) or choose another harness below.
                  </p>`:c}
            `:t.summary?o`<div
                class="harness-summary markdown-body"
                @escurel-wikilink=${d=>void this.openWikilink(d.detail)}
              >
                ${G(t.summary)}
              </div>`:c}
        ${t.steps.length?o`<ul class="harness-steps">
              ${t.steps.map(d=>o`<li>${d}</li>`)}
            </ul>`:i?o`<p class="helper-note">Searching your knowledge base and preparing suggestions…</p>`:c}
        ${t.suggestedCandidates.some(d=>d.pageId)?o`<div class="other-matches">
              ${t.suggestedCandidates.filter(d=>!!d.pageId).map(d=>o`
                    <div class="match-row">
                      <div class="match-row-main">
                        <div class="match-row-title">
                          <span class="match-row-name">${this.resolveTargetLabel(d.pageId)}</span>
                          <span class="skill-pill">${this.humanizeSkillLabel(d.pageId.split("/")[2]||"record")}</span>
                        </div>
                        ${d.rationale?o`<span class="match-row-snippet">${d.rationale}</span>`:c}
                      </div>
                      <div class="match-row-actions">
                        <button
                          type="button"
                          class="ghost"
                          @click=${()=>this.emitOpenPage(d.pageId)}
                        >
                          Preview
                        </button>
                        <button
                          type="button"
                          class="primary"
                          data-assign-harness-btn=${d.pageId}
                          ?disabled=${this.assigningId===e.event_id}
                          @click=${()=>void this.assignTarget(e.event_id,d.pageId)}
                        >
                          Assign
                        </button>
                      </div>
                    </div>
                  `)}
            </div>`:c}
      </section>
    `}renderAssignmentAssistant(e,t){let s=st(this.runtimes).onlineCount>0,a=this.assistExpandedByEvent[e.event_id]??!t,d=this.spotlightQuery.trim(),l=d.startsWith("markdown/")||d.startsWith("instances/");if(!a)return o`
        <button
          type="button"
          class="assist-toggle"
          data-action="toggle-assist"
          @click=${()=>{this.assistExpandedByEvent={...this.assistExpandedByEvent,[e.event_id]:!0}}}
        >
          Find another record, ask a harness, or create new
        </button>
      `;let h=(this.writableSkills.find(u=>u.id===this.createSkillId)?.fields??[]).filter(u=>u.required&&u.name!=="title"&&u.name!=="name"&&u.name!=="at");return o`
      <section class="assist-box" data-assist-panel=${e.event_id}>
        ${t?o`<div class="candidate-head">
              <span class="section-label">Assignment assistant</span>
              <button
                type="button"
                class="ghost"
                @click=${()=>{this.assistExpandedByEvent={...this.assistExpandedByEvent,[e.event_id]:!1}}}
              >
                Hide
              </button>
            </div>`:o`<p class="empty-match-lead">
              <strong>No strong match found yet</strong> — search your knowledge base, ask an agent harness, or create a new record.
            </p>`}

        <div class="segmented" role="group" aria-label="Assignment options">
          <button
            type="button"
            class="seg-btn"
            data-assist-mode="search"
            aria-pressed=${this.assistMode==="search"?"true":"false"}
            @click=${()=>{this.assistMode="search"}}
          >
            Search
          </button>
          <button
            type="button"
            class="seg-btn"
            data-assist-mode="harness"
            aria-pressed=${this.assistMode==="harness"?"true":"false"}
            @click=${()=>{this.assistMode="harness"}}
          >
            Ask Harness
          </button>
          <button
            type="button"
            class="seg-btn"
            data-assist-mode="create"
            aria-pressed=${this.assistMode==="create"?"true":"false"}
            @click=${()=>{this.assistMode="create",this.syncCreateFormForEvent(e)}}
          >
            Create New
          </button>
        </div>

        ${this.assistMode==="search"?o`
              <input
                type="text"
                class="spotlight-input"
                data-spotlight-search=${e.event_id}
                placeholder="Search records semantically or by keyword…"
                .value=${this.spotlightQuery}
                @input=${u=>{this.spotlightQuery=u.target.value,this.scheduleSpotlightSearch()}}
              />
              ${this.userSkills.length?o`<div class="pill-row" role="group" aria-label="Filter search by skill">
                    <button
                      type="button"
                      class="filter-chip"
                      aria-pressed=${this.spotlightSkill===""?"true":"false"}
                      @click=${()=>{this.spotlightSkill="",this.spotlightTouched=!!this.spotlightQuery.trim(),this.runSpotlightSearch()}}
                    >
                      All
                    </button>
                    ${this.userSkills.slice(0,8).map(u=>o`
                        <button
                          type="button"
                          class="filter-chip"
                          data-skill-filter=${u.id}
                          aria-pressed=${this.spotlightSkill===u.id?"true":"false"}
                          @click=${()=>{this.spotlightSkill=u.id,this.spotlightTouched=!0,this.runSpotlightSearch()}}
                        >
                          ${u.title||this.humanizeSkillLabel(u.id)}
                        </button>
                      `)}
                  </div>`:c}
              ${this.spotlightLoading?o`<div class="loading-card">Searching records…</div>`:this.spotlightResults.length||l?o`<div class="other-matches">
                      ${l?o`
                            <div class="match-row">
                              <div class="match-row-main">
                                <div class="match-row-title">
                                  <span class="match-row-name">${d}</span>
                                  <span class="skill-pill">Direct path</span>
                                </div>
                              </div>
                              <div class="match-row-actions">
                                <button
                                  type="button"
                                  class="primary"
                                  data-assign-direct-btn=${e.event_id}
                                  ?disabled=${this.assigningId===e.event_id}
                                  @click=${()=>void this.assignTarget(e.event_id,d)}
                                >
                                  Assign
                                </button>
                              </div>
                            </div>
                          `:c}
                      ${this.spotlightResults.map(u=>o`
                          <div class="match-row" data-search-hit=${u.pageId}>
                            <div class="match-row-main">
                              <div class="match-row-title">
                                <span class="match-row-name" title=${u.title}>${u.title}</span>
                                <span class="skill-pill">${this.humanizeSkillLabel(u.skill)}</span>
                              </div>
                              ${u.snippet?o`<span class="match-row-snippet">${u.snippet}</span>`:c}
                            </div>
                            <div class="match-row-actions">
                              <button
                                type="button"
                                class="ghost"
                                @click=${()=>this.emitOpenPage(u.pageId)}
                              >
                                Preview
                              </button>
                              <button
                                type="button"
                                data-assign-search-btn=${u.pageId}
                                ?disabled=${this.assigningId===e.event_id}
                                @click=${()=>void this.assignTarget(e.event_id,u.pageId,u.title)}
                              >
                                Assign
                              </button>
                            </div>
                          </div>
                        `)}
                    </div>`:this.spotlightTouched?o`<p class="helper-note">No matching records found. Try another term, pick a skill above, or switch to Create New.</p>`:o`<p class="helper-note">Type a topic or click a skill pill to browse existing records.</p>`}
            `:c}

        ${this.assistMode==="harness"?(()=>{let u=this.skills.find(x=>x.id===e.label_skill&&!Nt(x.id))?.id||this.userSkills[0]?.id||e.label_skill,v=this.skills.find(x=>x.id===u),f=te(v,this.triageTargetSelection,this.runtimes);return o`
                <p class="helper-note">
                  Ask a runner harness to search your knowledge base and suggest or assign the best record.
                </p>
                <div class="segmented" role="group" aria-label="Triage mode">
                  <button
                    type="button"
                    class="seg-btn"
                    data-triage-mode="plan"
                    aria-pressed=${this.harnessMode==="plan"?"true":"false"}
                    @click=${()=>{this.harnessMode="plan"}}
                  >
                    Suggest first
                  </button>
                  <button
                    type="button"
                    class="seg-btn"
                    data-triage-mode="run"
                    aria-pressed=${this.harnessMode==="run"?"true":"false"}
                    @click=${()=>{this.harnessMode="run"}}
                  >
                    Auto-assign
                  </button>
                </div>
                <escurel-run-target
                  .skill=${v}
                  .runtimes=${this.runtimes}
                  .selection=${this.triageTargetSelection}
                  @escurel-target-change=${x=>{this.triageTargetSelection=x.detail.selection}}
                ></escurel-run-target>
                <div class="drawer-actions">
                  <button
                    type="button"
                    class=${f.ctaMode==="queue"?"":"primary"}
                    data-ask-harness-btn=${e.event_id}
                    ?disabled=${this.harnessStartingFor===e.event_id||f.ctaMode==="disabled"}
                    @click=${()=>void this.askHarnessToTriage(e)}
                  >
                    ${this.harnessStartingFor===e.event_id?o`<span class="escurel-spinner" aria-hidden="true"></span>Starting…`:f.ctaMode==="queue"?"Queue Triage":"Ask Harness"}
                  </button>
                  <button
                    type="button"
                    data-copy-prompt-btn=${e.event_id}
                    @click=${()=>void this.copyTriagePrompt(e)}
                  >
                    ${this.copiedForEvent===e.event_id?"Copied":"Copy Prompt"}
                  </button>
                </div>
              `})():c}

        ${this.assistMode==="create"?this.writableSkills.length?o`
                <div class="create-grid">
                  <div class="field">
                    <label for="create-skill">Skill</label>
                    <select
                      id="create-skill"
                      .value=${this.createSkillId}
                      @change=${u=>{this.onCreateSkillChange(u.target.value)}}
                    >
                      ${this.writableSkills.map(u=>o`<option value=${u.id}>${u.title||this.humanizeSkillLabel(u.id)}</option>`)}
                    </select>
                  </div>
                  <div class="field">
                    <label for="create-title">Title</label>
                    <input
                      id="create-title"
                      type="text"
                      data-create-title=${e.event_id}
                      .value=${this.createTitle}
                      @input=${u=>{this.createTitle=u.target.value}}
                    />
                  </div>
                  ${h.map(u=>u.kind==="enum"&&u.values?.length?o`
                          <div class="field">
                            <label for=${`create-field-${u.name}`}>${u.label||this.humanizeSkillLabel(u.name)}</label>
                            <select
                              id=${`create-field-${u.name}`}
                              .value=${this.createFields[u.name]??u.values[0]}
                              @change=${v=>{this.createFields={...this.createFields,[u.name]:v.target.value}}}
                            >
                              ${u.values.map(v=>o`<option value=${v}>${v}</option>`)}
                            </select>
                          </div>
                        `:o`
                          <div class="field">
                            <label for=${`create-field-${u.name}`}>${u.label||this.humanizeSkillLabel(u.name)}</label>
                            <input
                              id=${`create-field-${u.name}`}
                              type="text"
                              .value=${this.createFields[u.name]??""}
                              @input=${v=>{this.createFields={...this.createFields,[u.name]:v.target.value}}}
                            />
                          </div>
                        `)}
                  <div class="field full-row">
                    <label for="create-notes">Notes (optional)</label>
                    <textarea
                      id="create-notes"
                      .value=${this.createNotes}
                      @input=${u=>{this.createNotes=u.target.value}}
                    ></textarea>
                  </div>
                </div>
                <div class="drawer-actions">
                  <button
                    type="button"
                    class="primary"
                    data-create-assign-btn=${e.event_id}
                    ?disabled=${this.creating||this.assigningId===e.event_id}
                    @click=${()=>void this.createAndAssign(e)}
                  >
                    ${this.creating?o`<span class="escurel-spinner" aria-hidden="true"></span>Creating…`:"Create & Assign"}
                  </button>
                </div>
              `:o`<p class="helper-note">No writable markdown skills are available in this knowledge base.</p>`:c}
      </section>
    `}renderDetailPane(e){let t=this.diagnostics?.events?.[e.event_id],i=this.candidatesByEvent[e.event_id],s=!!this.candidatesLoadingByEvent[e.event_id],a=!!(!e.instance_page_id&&i?.some(v=>v.confidence==="high"||v.confidence==="medium")),d=this.humanizeStatus(e,t,{hasSuggestedCandidate:a}),l=En(e)||ft(e,420),p=this.ingestDocByEvent[e.event_id],h=i?.[0],u=i?.slice(1)??[];return o`
      <div class="detail-inner" data-detail-event-id=${e.event_id}>
        <div class="detail-header">
          <div class="detail-title-row">
            <h2 class="detail-title">${e.title||e.event_id}</h2>
            <div class="detail-header-actions">
              <span class=${`badge ${d.tone}`} data-diag-state=${t?.state??""}>
                <span class="event-status-dot" aria-hidden="true"></span>${d.label}
              </span>
              ${this.canDismiss&&this.transport?.dismissEvent&&e.status==="inbox"?o`<button
                    type="button"
                    class="btn-delete"
                    data-action="dismiss-event"
                    data-dismiss-event=${e.event_id}
                    ?disabled=${this.dismissingId===e.event_id}
                    @click=${()=>{this.confirmDismissId=this.confirmDismissId===e.event_id?void 0:e.event_id}}
                  >
                    Dismiss
                  </button>`:c}
            </div>
          </div>
          ${this.confirmDismissId===e.event_id?_e({message:`Dismiss "${e.title||e.event_id}" from Inbox?`,button:"Dismiss",detail:"Removes this item from your Inbox without assigning it to a record."},()=>void this.dismissInboxEvent(e),()=>{this.confirmDismissId=void 0},{busy:this.dismissingId===e.event_id,busyLabel:"Dismissing\u2026"}):c}
          <div class="event-meta">
            <span>${this.humanizeSkillLabel(e.label_skill)}</span>
            ${e.source?o`<span>· ${this.humanizeSkillLabel(e.source)}</span>`:c}
            ${e.at?o`<span title=${re(e.at)}>· ${De(e.at)}</span>`:c}
          </div>
        </div>

        ${l||p&&h?.pageId!==p.pageId?o`
              <div class="preview-block">
                ${l?o`<p class="event-body">${l}</p>`:c}
                ${p&&h?.pageId!==p.pageId?o`<div class="linked-doc-row">
                      <span>Uploaded file: <strong>${p.title}</strong></span>
                      <button
                        type="button"
                        class="link"
                        @click=${()=>this.emitOpenPage(p.pageId)}
                      >
                        Open
                      </button>
                    </div>`:c}
              </div>
            `:c}

        ${d.hint?o`<div class="diag-line">${d.hint}</div>`:c}

        ${e.instance_page_id?(()=>{let v=this.humanizeSkillLabel(e.label_skill||"Skill"),f=this.skills.find(z=>z.id===e.label_skill),x=te(f,this.assignedTargetSelection,this.runtimes),y=!!this.transport?.captureEvent&&e.status!=="processed"&&!e.run_id&&!!e.label_skill&&!e.label_skill.startsWith("escurel:"),w=this.triggeredRunByEvent[e.event_id],b=this.triggeringEventKey===`${e.event_id}:run`,_=this.triggeringEventKey===`${e.event_id}:plan`,E=!!this.triggeringEventKey||x.ctaMode==="disabled";return o`
                <section class="assigned-card">
                  <div class="assigned-head">
                    <div class="assigned-info">
                      <span class="section-label">Assigned record</span>
                      <span class="assigned-title">${this.resolveTargetLabel(e.instance_page_id)}</span>
                    </div>
                    <div class="candidate-actions">
                      <button
                        type="button"
                        class=${y?"":"primary"}
                        data-open-page=${e.instance_page_id}
                        @click=${()=>this.emitOpenPage(e.instance_page_id)}
                      >
                        Open record
                      </button>
                      ${e.run_id?o`<button
                            type="button"
                            data-open-run=${e.run_id}
                            @click=${()=>this.emitOpenRun({runId:e.run_id,eventId:e.event_id,skill:e.label_skill,pageId:e.instance_page_id})}
                          >
                            View run →
                          </button>`:w?o`<button
                              type="button"
                              data-open-run=${w.runId??w.eventId}
                              @click=${()=>this.emitOpenRun({...w.runId?{runId:w.runId}:{},eventId:w.eventId,skill:e.label_skill,pageId:e.instance_page_id})}
                            >
                              View run →
                            </button>`:c}
                    </div>
                  </div>
                  ${y?o`<div class="assigned-run-row">
                        <escurel-run-target
                          compact
                          .skill=${f}
                          .runtimes=${this.runtimes}
                          .selection=${this.assignedTargetSelection}
                          @escurel-target-change=${z=>{this.assignedTargetSelection=z.detail.selection}}
                        ></escurel-run-target>
                        <div class="assigned-run-actions">
                          <button
                            type="button"
                            data-plan-assigned=${e.event_id}
                            ?disabled=${E}
                            @click=${()=>void this.triggerAssignedEvent(e,"plan")}
                          >
                            ${_?o`<span class="escurel-spinner" aria-hidden="true"></span>Planning…`:"Plan"}
                          </button>
                          <button
                            type="button"
                            class=${x.ctaMode==="queue"?"":"primary"}
                            data-run-assigned=${e.event_id}
                            ?disabled=${E}
                            @click=${()=>void this.triggerAssignedEvent(e,"run")}
                          >
                            ${b?o`<span class="escurel-spinner" aria-hidden="true"></span>Starting…`:x.ctaMode==="queue"?`Queue ${v}`:`Run ${v}`}
                          </button>
                        </div>
                      </div>`:c}
                </section>
              `})():o`
              ${s&&!i?o`<div class="loading-card">Searching your knowledge base for matching records…</div>`:h?o`
                      <section class="candidate-primary" data-top-candidate=${h.pageId}>
                        <div class="candidate-head">
                          <span class="section-label">Suggested match</span>
                          <span class="badge teal">${h.reason}</span>
                        </div>
                        <div class="candidate-title-group">
                          <span class="candidate-title">${h.title}</span>
                          <span class="skill-pill">${this.humanizeSkillLabel(h.skill)}</span>
                        </div>
                        ${h.snippet?o`<p class="candidate-snippet">${h.snippet}</p>`:c}
                        <div class="candidate-actions">
                          <button
                            type="button"
                            class="primary"
                            data-assign-candidate-btn=${h.pageId}
                            ?disabled=${this.assigningId===e.event_id}
                            @click=${()=>void this.assignTarget(e.event_id,h.pageId,h.title)}
                          >
                            ${this.assigningId===e.event_id?o`<span class="escurel-spinner" aria-hidden="true"></span>Assigning…`:`Assign to "${h.title}"`}
                          </button>
                          <button
                            type="button"
                            @click=${()=>this.emitOpenPage(h.pageId)}
                          >
                            Preview
                          </button>
                        </div>
                      </section>
                      ${u.length?o`
                            <span class="section-label">Other close matches</span>
                            <div class="other-matches">
                              ${u.map(v=>o`
                                  <div class="match-row" data-candidate-row=${v.pageId}>
                                    <div class="match-row-main">
                                      <div class="match-row-title">
                                        <span class="match-row-name" title=${v.title}>${v.title}</span>
                                        <span class="skill-pill">${this.humanizeSkillLabel(v.skill)}</span>
                                      </div>
                                      ${v.snippet?o`<span class="match-row-snippet">${v.snippet}</span>`:o`<span class="match-row-snippet">${v.reason}</span>`}
                                    </div>
                                    <div class="match-row-actions">
                                      <button
                                        type="button"
                                        class="ghost"
                                        @click=${()=>this.emitOpenPage(v.pageId)}
                                      >
                                        Preview
                                      </button>
                                      <button
                                        type="button"
                                        data-assign-candidate-btn=${v.pageId}
                                        ?disabled=${this.assigningId===e.event_id}
                                        @click=${()=>void this.assignTarget(e.event_id,v.pageId,v.title)}
                                      >
                                        Assign
                                      </button>
                                    </div>
                                  </div>
                                `)}
                            </div>
                          `:c}
                    `:c}

              ${this.renderHarnessCard(e)}
              ${!s||i?this.renderAssignmentAssistant(e,!!h):c}
            `}

        <details class="event-details">
          <summary>Technical details</summary>
          <div class="details-grid">
            <span>Event ID: ${e.event_id}</span>
            ${e.instance_page_id?o`<span>Target path: ${e.instance_page_id}</span>`:c}
            ${t?.reason?o`<span>Diagnostic: ${t.reason}</span>`:c}
            ${Cn(e)?o`<details class="event-raw">
                  <summary>Raw event data</summary>
                  <pre>${Bt(e.body??void 0)}</pre>
                </details>`:c}
          </div>
        </details>
      </div>
    `}renderLogEventCard(e){let t=En(e),i=this.humanizeStatus(e,void 0);return o`
      <article class="event-card" data-event-id=${e.event_id}>
        <div class="event-top">
          <span class="event-title">${e.title||e.event_id}</span>
          <span class=${`badge ${i.tone}`}>
            <span class="event-status-dot" aria-hidden="true"></span>${i.label}
          </span>
        </div>
        <div class="event-meta">
          <span>${this.humanizeSkillLabel(e.label_skill)}</span>
          ${e.source?o`<span>· ${this.humanizeSkillLabel(e.source)}</span>`:c}
          ${e.at?o`<span>· ${re(e.at)}</span>`:c}
          ${e.instance_page_id?o`<span>· ${this.resolveTargetLabel(e.instance_page_id)}</span>`:o`<span>· Unassigned</span>`}
        </div>
        ${t?o`<p class="event-body">${t}</p>`:c}
        <div class="event-actions">
          ${e.instance_page_id?o`<button
                type="button"
                data-open-page=${e.instance_page_id}
                @click=${()=>this.emitOpenPage(e.instance_page_id)}
              >
                Open record
              </button>`:c}
          ${e.run_id?o`<button
                type="button"
                data-open-run=${e.run_id}
                @click=${()=>this.emitOpenRun({runId:e.run_id,eventId:e.event_id,skill:e.label_skill,...e.instance_page_id?{pageId:e.instance_page_id}:{}})}
              >
                View run →
              </button>`:c}
        </div>
        <details class="event-details">
          <summary>Details</summary>
          <div class="details-grid">
            <span>Event ID: ${e.event_id}</span>
            ${e.instance_page_id?o`<span>Target path: ${e.instance_page_id}</span>`:c}
            ${Cn(e)?o`<details class="event-raw">
                  <summary>Raw event data</summary>
                  <pre>${Bt(e.body??void 0)}</pre>
                </details>`:c}
          </div>
        </details>
      </article>
    `}renderOutboxBanner(){let e=this.outboxItems??[];if(!e.length)return c;let t=e.slice(0,2).map(a=>a.title||a.event_id).join(", "),i=e.length>2?` +${e.length-2} more`:"",s=e.find(a=>a.error)?.error;return o`
      <div class="outbox-banner" data-outbox-banner role="status">
        <span class="outbox-banner-text">
          <strong>Offline outbox (${e.length}):</strong>
          <span>${t}${i}</span>
          ${s?o`<span class="muted">(${s})</span>`:c}
        </span>
        <button
          type="button"
          data-action="retry-outbox"
          @click=${()=>this.dispatchEvent(new CustomEvent("escurel-outbox-flush",{bubbles:!0,composed:!0}))}
        >
          Retry
        </button>
      </div>
    `}renderUndoBar(){if(!this.heldDecisions.length)return c;let e=this.heldDecisions.find(s=>s.id===this.lastHeldId)??this.heldDecisions[this.heldDecisions.length-1],t=e.item.action==="approve"?"Approved":"Discarded",i=this.heldDecisions.length>1?` (+${this.heldDecisions.length-1} more queued)`:"";return o`
      <div class="undo-bar" data-undo-bar role="status">
        <span>${t} "${e.item.title}"${i} — committing shortly</span>
        <button type="button" data-action="undo-decision" @click=${()=>this.undoLastDecision()}>
          Undo (Z)
        </button>
      </div>
    `}renderStackMode(){let e=this.currentStackDraft,t=this.stackQueueIds.filter(l=>this.visibleDrafts.some(p=>p.draft_id===l)).length,i=Math.max(this.stackTotal,t),s=Math.max(0,i-t),a=e?s+1:i,d=i>0?Math.min(100,Math.round(s/i*100)):100;return o`
      <div class="stack-shell" data-stack-mode>
        <div class="stack-header">
          <div>
            <strong>Review stack</strong>
            <span class="muted"> · ${e?`${a} of ${i}`:`${i} of ${i} complete`}</span>
          </div>
          <button
            type="button"
            data-action="exit-stack"
            @click=${()=>{this.stackMode=!1}}
          >
            Exit stack
          </button>
        </div>
        <div class="stack-progress-track" role="progressbar" aria-valuenow=${d} aria-valuemin="0" aria-valuemax="100">
          <div class="stack-progress-fill" style=${`width:${d}%`}></div>
        </div>
        ${this.renderUndoBar()}
        ${e?o`
              <escurel-draft-review
                .draft=${e}
                .diff=${this.draftDiffsById[e.draft_id]}
                .diffError=${this.draftDiffErrorsById[e.draft_id]??""}
                @draft-approve=${l=>this.decideDraftInStack(l.detail.draft,"approve",l.detail.editedContent)}
                @draft-discard=${l=>this.decideDraftInStack(l.detail.draft,"discard")}
              ></escurel-draft-review>
              <div class="stack-actions">
                <span class="stack-shortcuts">
                  Shortcuts: <kbd>A</kbd> Approve · <kbd>R</kbd> Discard · <kbd>S</kbd> Skip · <kbd>Z</kbd> Undo
                </span>
                <div class="candidate-actions">
                  <button
                    type="button"
                    data-action="stack-skip"
                    @click=${()=>this.skipCurrentStackDraft()}
                  >
                    Skip (S)
                  </button>
                </div>
              </div>
            `:o`
              <div class="stack-complete" data-stack-complete>
                <strong>All caught up</strong>
                <span class="muted">
                  ${this.stackSkippedIds.length?`${this.stackSkippedIds.length} draft${this.stackSkippedIds.length===1?"":"s"} skipped for later.`:"Every draft in this stack has been decided."}
                </span>
                <div class="candidate-actions">
                  ${this.stackSkippedIds.length?o`<button
                        type="button"
                        @click=${()=>{this.stackQueueIds=[...this.stackSkippedIds],this.stackSkippedIds=[]}}
                      >
                        Review skipped (${this.stackSkippedIds.length})
                      </button>`:c}
                  <button
                    type="button"
                    class="primary"
                    @click=${()=>{this.stackMode=!1}}
                  >
                    Back to Inbox
                  </button>
                </div>
              </div>
            `}
      </div>
    `}renderInboxView(){if(this.stackMode)return this.renderStackMode();let e=this.visibleDrafts,t=this.groupedCaptures,s=!0?o`
          <div class="inbox-top-bar">
            <div class="inbox-filter-pills" role="group" aria-label="Filter inbox category">
              <button
                type="button"
                class="filter-chip"
                data-inbox-filter="all"
                aria-pressed=${this.inboxFilter==="all"?"true":"false"}
                @click=${()=>{this.inboxFilter="all"}}
              >
                All (${e.length+t.length})
              </button>
              <button
                type="button"
                class="filter-chip"
                data-inbox-filter="approvals"
                aria-pressed=${this.inboxFilter==="approvals"?"true":"false"}
                @click=${()=>{this.inboxFilter="approvals",e[0]&&this.selectDraft(e[0].draft_id)}}
              >
                Approvals (${e.length})
              </button>
              <button
                type="button"
                class="filter-chip"
                data-inbox-filter="captures"
                aria-pressed=${this.inboxFilter==="captures"?"true":"false"}
                @click=${()=>{this.inboxFilter="captures",this.selectedDraftId=void 0}}
              >
                Captures (${t.length})
              </button>
            </div>
            ${e.length>0?o`<button
                  type="button"
                  class="stack-launch-btn"
                  data-action="review-stack"
                  @click=${()=>this.startReviewStack()}
                >
                  Review stack (${e.length})
                </button>`:c}
          </div>
        `:c,a=this.inboxFilter!=="captures",d=this.inboxFilter!=="approvals",l=a?e:[],p=d?this.filteredGroups:[];if(!l.length&&!p.length&&!t.length&&!e.length)return o`
        ${s}
        ${this.renderOutboxBanner()}
        ${this.renderUndoBar()}
        <div class="empty-state empty-state-margin" role="status">
          ${this.loading?"Loading inbox\u2026":"Inbox is clear. Capture an event to trigger a run."}
        </div>
      `;let h=t.filter(w=>w.events.some(b=>!b.instance_page_id)).length,u=t.length-h,v=d&&h>0&&u>0,f=a?this.selectedDraft:void 0,y=(!f&&d?this.selectedGroup:void 0)?.events[0];return o`
      ${s}
      ${this.renderOutboxBanner()}
      ${this.renderUndoBar()}
      <div class="triage-split">
        <aside class="queue-pane" aria-label="Inbox queue">
          ${v?o`
                <div class="queue-filters" role="group" aria-label="Filter inbox items">
                  <button
                    type="button"
                    class="filter-chip"
                    data-queue-filter="all"
                    aria-pressed=${this.queueFilter==="all"?"true":"false"}
                    @click=${()=>{this.queueFilter="all"}}
                  >
                    All (${t.length})
                  </button>
                  <button
                    type="button"
                    class="filter-chip"
                    data-queue-filter="unassigned"
                    aria-pressed=${this.queueFilter==="unassigned"?"true":"false"}
                    @click=${()=>{this.queueFilter="unassigned"}}
                  >
                    Needs assignment (${h})
                  </button>
                  <button
                    type="button"
                    class="filter-chip"
                    data-queue-filter="assigned"
                    aria-pressed=${this.queueFilter==="assigned"?"true":"false"}
                    @click=${()=>{this.queueFilter="assigned"}}
                  >
                    Assigned (${u})
                  </button>
                </div>
              `:c}
          <div class="queue-list" @keydown=${this.onQueueKey}>
            ${l.map(w=>{let b=$e(w,this.draftDiffsById[w.draft_id]),_=f?.draft_id===w.draft_id;return o`
                <button
                  type="button"
                  class="inbox-row draft-queue-row"
                  data-draft-id=${w.draft_id}
                  aria-current=${_?"true":"false"}
                  @click=${()=>this.selectDraft(w.draft_id)}
                >
                  <div class="row-top">
                    <span class="row-title" title=${b.headline}>${b.headline}</span>
                    ${w.created_at?o`<span class="row-date" title=${re(w.created_at)}>${De(w.created_at)}</span>`:c}
                  </div>
                  <div class="row-bottom">
                    <span class="row-meta">${b.skillLabel}</span>
                    <span class="draft-row-tag">${b.isNewPage?"New draft":"Approval"}</span>
                  </div>
                </button>
              `})}
            ${p.map(w=>{let b=w.events[0],_=this.diagnostics?.events?.[b.event_id],T=this.candidatesByEvent[b.event_id],E=!!(!b.instance_page_id&&T?.some(F=>F.confidence==="high"||F.confidence==="medium")),z=this.humanizeStatus(b,_,{hasSuggestedCandidate:E}),O=z.label==="Match suggested"?"Suggested":z.label,X=!f&&y?.event_id===b.event_id;return o`
                <button
                  type="button"
                  class="inbox-row"
                  data-event-id=${b.event_id}
                  data-diag-state=${_?.state??""}
                  aria-current=${X?"true":"false"}
                  @click=${()=>this.selectEvent(b.event_id)}
                >
                  <div class="row-top">
                    <span class="row-title" title=${w.representativeTitle}>
                      ${w.representativeTitle}
                    </span>
                    ${w.count>1?o`<span class="group-count-badge" data-group-count=${w.count}>${w.count}</span>`:c}
                    ${w.latestTimestamp?o`<span class="row-date" title=${re(w.latestTimestamp)}>${De(w.latestTimestamp)}</span>`:c}
                  </div>
                  <div class="row-bottom">
                    <span class="row-meta">
                      ${this.humanizeSkillLabel(b.label_skill)}${b.source?` \xB7 ${this.humanizeSkillLabel(b.source)}`:""}
                    </span>
                    <span class=${`row-state ${z.tone}`}>
                      <span class="event-status-dot" aria-hidden="true"></span>${O}
                    </span>
                  </div>
                </button>
              `})}
            ${d&&this.inbox.hasMore?o`<button
                  type="button"
                  class="queue-more"
                  @click=${()=>void this.guard(()=>this.loadInbox(!0))}
                >
                  Load more
                </button>`:c}
          </div>
        </aside>
        <section class="detail-pane" aria-label="Selected inbox item">
          ${f?o`<div class="detail-inner">
                <escurel-draft-review
                  .draft=${f}
                  .diff=${this.draftDiffsById[f.draft_id]}
                  .diffError=${this.draftDiffErrorsById[f.draft_id]??""}
                  .busy=${this.decidingDraftId===f.draft_id}
                  .busyAction=${this.decidingDraftId===f.draft_id?this.decidingDraftAction:void 0}
                  @draft-approve=${w=>void this.decideDraftDirect(w.detail.draft,"approve",w.detail.editedContent)}
                  @draft-discard=${w=>void this.decideDraftDirect(w.detail.draft,"discard")}
                ></escurel-draft-review>
              </div>`:y?this.renderDetailPane(y):o`<div class="empty-state">Select an inbox item to triage it.</div>`}
        </section>
      </div>
    `}render(){let t=st(this.runtimes).onlineCount>0,i=this.visibleDrafts.length+this.groupedCaptures.length,s=o`
      ${t?c:o`<button
            type="button"
            class="runner-offline-btn"
            data-action="start-runner"
            @click=${()=>this.emitStartRunner()}
          >
            Runner offline · Start
          </button>`}
      <button
        type="button"
        data-action="quick-capture"
        @click=${()=>this.dispatchEvent(new CustomEvent("escurel-quick-capture",{bubbles:!0,composed:!0}))}
      >
        + Capture
      </button>
      <button
        type="button"
        class="primary"
        data-action="toggle-capture"
        @click=${()=>{this.triggerOpen=!0}}
      >
        + Run Skill
      </button>
      ${this.hideHeader?c:o`<button type="button" @click=${()=>void this.refresh()}>Refresh</button>`}
    `,a=!!(this.loading||this.assigningId||this.dismissingId||this.creating||this.harnessStartingFor||this.triggeringEventKey),d=this.dismissingId?"Dismissing inbox item\u2026":this.assigningId?"Assigning inbox item\u2026":this.creating?"Creating record\u2026":this.harnessStartingFor?"Starting harness\u2026":this.triggeringEventKey?"Starting skill run\u2026":"Loading inbox\u2026";return o`
      ${a?o`<div class="escurel-progress-bar" role="progressbar" aria-label=${d}></div>`:c}
      ${this.hideHeader?c:o`<header class="panel-header">
            <span class="title">Inbox &amp; Events</span>
            ${s}
          </header>`}

      <nav class="tabs" role="tablist" aria-label="Inbox and Event Log tabs" @keydown=${this.onTabKey}>
        <button
          type="button"
          role="tab"
          class="tab-btn"
          data-tab="inbox"
          id="tab-inbox"
          aria-controls="events-panel"
          tabindex=${this.tab==="inbox"?"0":"-1"}
          aria-selected=${this.tab==="inbox"?"true":"false"}
          @click=${()=>void this.switchTab("inbox")}
        >
          Inbox (${i})
        </button>
        <button
          type="button"
          role="tab"
          class="tab-btn"
          data-tab="log"
          id="tab-log"
          aria-controls="events-panel"
          tabindex=${this.tab==="log"?"0":"-1"}
          aria-selected=${this.tab==="log"?"true":"false"}
          @click=${()=>void this.switchTab("log")}
        >
          Event Log
        </button>
        ${this.hideHeader?o`<span class="tabs-spacer"></span><div class="tabs-actions">${s}</div>`:c}
      </nav>

      <main class=${this.tab==="log"?"body log-view":"body"}>
        ${this.errorMessage||this.statusMessage?o`<div class="banner-wrap">
              ${this.errorMessage?o`<div class="banner error" role="alert">${this.errorMessage}</div>`:c}
              ${this.statusMessage?o`<div class="banner ok" role="status">
                    <span>${this.statusMessage}</span>
                    <span class="banner-actions">
                      ${this.statusOpenPageId?o`<button
                            type="button"
                            class="link"
                            @click=${()=>this.emitOpenPage(this.statusOpenPageId)}
                          >
                            Open record →
                          </button>`:c}
                      ${this.lastCaptured?o`<button
                            type="button"
                            class="link"
                            @click=${()=>this.emitOpenRun({eventId:this.lastCaptured.eventId,...this.lastCaptured.runId?{runId:this.lastCaptured.runId}:{}})}
                          >
                            Open run →
                          </button>`:c}
                      <button
                        type="button"
                        class="link"
                        aria-label="Dismiss message"
                        @click=${()=>{this.statusMessage="",this.statusOpenPageId=void 0,this.lastCaptured=void 0}}
                      >
                        ×
                      </button>
                    </span>
                  </div>`:c}
            </div>`:c}

        ${this.tab==="inbox"?o`<div
              id="events-panel"
              class="inbox-tabpanel"
              role="tabpanel"
              aria-labelledby="tab-inbox"
            >
              ${this.renderInboxView()}
            </div>`:o`<div
              id="events-panel"
              class="rows"
              role="tabpanel"
              aria-labelledby="tab-log"
            >
              <div class="filter-bar">
                <label for="log-label-filter">Filter by skill</label>
                <input
                  id="log-label-filter"
                  type="text"
                  name="log-label-filter"
                  placeholder="escurel:run"
                  .value=${this.logLabelFilter}
                  @input=${l=>{this.logLabelFilter=l.target.value}}
                />
                <button
                  type="button"
                  data-action="apply-log-filter"
                  @click=${()=>void this.guard(()=>this.loadEventLog(!1))}
                >
                  Apply
                </button>
              </div>
              ${this.log.events.length?o`
                    ${this.log.events.map(l=>this.renderLogEventCard(l))}
                    ${this.log.hasMore?o`<button type="button" @click=${()=>void this.guard(()=>this.loadEventLog(!0))}>
                          Load more
                        </button>`:c}
                  `:o`<div class="empty-state" role="status">
                    No events found for <code>${this.logLabelFilter||"escurel:run"}</code>.
                  </div>`}
            </div>`}
      </main>
      ${this.renderInlinePreview()}
      <escurel-trigger-dialog
        .open=${this.triggerOpen}
        .transport=${this.transport}
        .skills=${this.skills}
        .runtimes=${this.runtimes}
        @escurel-close=${()=>{this.triggerOpen=!1}}
        @escurel-triggered=${l=>{this.lastCaptured={eventId:l.detail.eventId,...l.detail.runId?{runId:l.detail.runId}:{}},this.statusMessage=`Captured event ${l.detail.eventId}.`,this.statusOpenPageId=void 0,this.dispatchEvent(new CustomEvent("escurel-run-triggered",{bubbles:!0,composed:!0,detail:{source:"inbox-dialog",eventId:l.detail.eventId,runId:l.detail.runId}})),this.loadInbox(!1)}}
      ></escurel-trigger-dialog>
    `}};g([k({attribute:!1})],R.prototype,"transport",2),g([k({type:Boolean})],R.prototype,"hideHeader",2),g([k({type:String})],R.prototype,"initialEventId",2),g([k({type:String})],R.prototype,"initialDraftId",2),g([k({attribute:!1})],R.prototype,"outboxItems",2),g([k({type:Number})],R.prototype,"holdMs",2),g([k({type:Boolean})],R.prototype,"inlinePreview",2),g([k({type:Boolean})],R.prototype,"pushActive",2),g([m()],R.prototype,"tab",2),g([m()],R.prototype,"inbox",2),g([m()],R.prototype,"diagnostics",2),g([m()],R.prototype,"queueFilter",2),g([m()],R.prototype,"inboxFilter",2),g([m()],R.prototype,"selectedEventId",2),g([m()],R.prototype,"selectedDraftId",2),g([m()],R.prototype,"drafts",2),g([m()],R.prototype,"canListDrafts",2),g([m()],R.prototype,"draftDiffsById",2),g([m()],R.prototype,"draftDiffErrorsById",2),g([m()],R.prototype,"decidingDraftId",2),g([m()],R.prototype,"decidingDraftAction",2),g([m()],R.prototype,"stackMode",2),g([m()],R.prototype,"stackQueueIds",2),g([m()],R.prototype,"stackSkippedIds",2),g([m()],R.prototype,"stackTotal",2),g([m()],R.prototype,"heldDecisions",2),g([m()],R.prototype,"lastHeldId",2),g([m()],R.prototype,"log",2),g([m()],R.prototype,"logLabelFilter",2),g([m()],R.prototype,"skills",2),g([m()],R.prototype,"runtimes",2),g([m()],R.prototype,"loading",2),g([m()],R.prototype,"errorMessage",2),g([m()],R.prototype,"statusMessage",2),g([m()],R.prototype,"statusOpenPageId",2),g([m()],R.prototype,"candidatesByEvent",2),g([m()],R.prototype,"candidatesLoadingByEvent",2),g([m()],R.prototype,"ingestDocByEvent",2),g([m()],R.prototype,"resolvedTitlesByPage",2),g([m()],R.prototype,"assignDrafts",2),g([m()],R.prototype,"assigningId",2),g([m()],R.prototype,"canDismiss",2),g([m()],R.prototype,"confirmDismissId",2),g([m()],R.prototype,"dismissingId",2),g([m()],R.prototype,"assistExpandedByEvent",2),g([m()],R.prototype,"assistMode",2),g([m()],R.prototype,"spotlightQuery",2),g([m()],R.prototype,"spotlightSkill",2),g([m()],R.prototype,"spotlightResults",2),g([m()],R.prototype,"spotlightLoading",2),g([m()],R.prototype,"spotlightTouched",2),g([m()],R.prototype,"harnessMode",2),g([m()],R.prototype,"triageTargetSelection",2),g([m()],R.prototype,"assignedTargetSelection",2),g([m()],R.prototype,"harnessStartingFor",2),g([m()],R.prototype,"harnessTriageByEvent",2),g([m()],R.prototype,"copiedForEvent",2),g([m()],R.prototype,"createSkillId",2),g([m()],R.prototype,"createTitle",2),g([m()],R.prototype,"createNotes",2),g([m()],R.prototype,"createFields",2),g([m()],R.prototype,"creating",2),g([m()],R.prototype,"previewOpen",2),g([m()],R.prototype,"previewLoading",2),g([m()],R.prototype,"previewError",2),g([m()],R.prototype,"previewPage",2),g([m()],R.prototype,"triggerOpen",2),g([m()],R.prototype,"lastCaptured",2),g([m()],R.prototype,"triggeringEventKey",2),g([m()],R.prototype,"triggeredRunByEvent",2);customElements.get("escurel-inbox-panel")||customElements.define("escurel-inbox-panel",R);function Xm(n){return new Te({workspace:n})}function Zm(n,r){let e=document.createElement("escurel-knowledge-explorer");return r.initialPageId&&(e.initialPageId=r.initialPageId),e.hostCapabilities=["show-runs","open-run","open-thread"],e.transport=new Te({workspace:r.workspace}),n.replaceChildren(e),e}function ev(n,r){let e=document.createElement("escurel-inspector-shell");return r.activeTab&&(e.activeTab=r.activeTab),r.initialQueryRef&&(e.initialQueryRef=r.initialQueryRef),r.defaultToolProfile&&(e.defaultToolProfile=r.defaultToolProfile),e.transport=new Te({workspace:r.workspace}),n.replaceChildren(e),e}function tv(n,r){let e=document.createElement("escurel-runs-panel");return r.initialRunId&&(e.initialRunId=r.initialRunId),r.pushActive!==void 0&&(e.pushActive=r.pushActive),e.transport=new Te({workspace:r.workspace}),n.replaceChildren(e),e}function rv(n,r){let e=document.createElement("escurel-chat-panel");return r.channel&&(e.channel=r.channel),r.channels&&(e.channels=r.channels),e.transport=new Te({workspace:r.workspace}),n.replaceChildren(e),e}function nv(n,r){let e=document.createElement("escurel-inbox-panel");return r.pushActive!==void 0&&(e.pushActive=r.pushActive),e.transport=new Te({workspace:r.workspace}),n.replaceChildren(e),e}export{hi as AGENT_SKILL_ID,$n as EscurelChat,Pe as EscurelChatPanel,pn as EscurelDetails,R as EscurelInboxPanel,N as EscurelInspectorShell,D as EscurelKnowledgeExplorer,pt as EscurelOverview,ke as EscurelPageAsUi,_r as EscurelReviewPreview,de as EscurelRunDetail,U as EscurelRunRail,Ne as EscurelRunTarget,fe as EscurelRunTranscript,q as EscurelRunsPanel,gt as EscurelSkillPage,le as EscurelThreadCanvas,K as EscurelTriggerDialog,mo as KNOWLEDGE_EXTRA_TOOL_NAMES,vo as KNOWLEDGE_PROFILE_TOOL_NAMES,xo as KNOWLEDGE_PROFILE_TOOL_SET,Wg as MAX_ZOOM,Vg as MIN_ZOOM,ic as NIDOREL_LIGHT_CSS,Mo as NIDOREL_LIGHT_TOKENS,zn as PERSONAL_PROFILE_TOOL_NAMES,bo as PERSONAL_PROFILE_TOOL_SET,Ko as RUN_CONTROL_LABEL,Qo as RUN_CONTROL_RESULT_LABEL,Te as TauriTransport,pi as buildApprovalEvent,mi as buildListInstancesArgs,ot as buildManualTriggerEvent,Yo as buildRunControlEvent,fi as buildSearchArgs,xl as buildThreadGraph,zs as clampZoom,Ye as collectRecentRuns,Xm as createTauriTransport,Yr as deriveCapabilities,ri as fieldRows,Vt as filterToolsByProfile,Os as fitToBounds,vd as isDuplicateDocumentBody,rv as mountEscurelChat,Zm as mountEscurelExplorer,nv as mountEscurelInbox,ev as mountEscurelInspector,tv as mountEscurelRuns,bi as normalizeNeighbours,Jr as normalizeToolDescriptors,Ns as panToReveal,Bs as personIcon,xi as resolveCapabilities,er as sendRunControlViaTransport,Qt as splitButton,st as summarizeOnlineRuntimes,B as theme,vi as toServerNeighbourDirection,Ls as typeIcon,gi as unwrapMcpToolResult,yn as zoomAboutPoint};
/*! Bundled license information:

@lit/reactive-element/css-tag.js:
  (**
   * @license
   * Copyright 2019 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/reactive-element.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

lit-html/lit-html.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

lit-element/lit-element.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

lit-html/is-server.js:
  (**
   * @license
   * Copyright 2022 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/decorators/custom-element.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/decorators/property.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/decorators/state.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/decorators/event-options.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/decorators/base.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/decorators/query.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/decorators/query-all.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/decorators/query-async.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/decorators/query-assigned-elements.js:
  (**
   * @license
   * Copyright 2021 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

@lit/reactive-element/decorators/query-assigned-nodes.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)

lit-html/directive.js:
  (**
   * @license
   * Copyright 2017 Google LLC
   * SPDX-License-Identifier: BSD-3-Clause
   *)
*/
