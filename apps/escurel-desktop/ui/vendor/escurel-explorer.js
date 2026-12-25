var Ss=Object.defineProperty;var Rs=Object.getOwnPropertyDescriptor;var p=(n,r,e,t)=>{for(var i=t>1?void 0:t?Rs(r,e):r,s=n.length-1,a;s>=0;s--)(a=n[s])&&(i=(t?a(r,e,i):a(i))||i);return t&&i&&Ss(r,e,i),i};var rn=["list_skills","list_instances","search","resolve","expand","neighbours","update_page","delete_page","ingest_upload","provenance_ancestry"],Is=["fetch_blob","validate","capture_event","list_events","list_inbox","assign_event","dismiss_event","query_instance","list_drafts","diff_draft","promote_draft","discard_draft"],Es=[...rn,...Is],Cs=new Set(rn),Ps=new Set(Es);function mt(n,r){return r==="personal"?n.filter(e=>Cs.has(e.name)):r==="knowledge"?n.filter(e=>Ps.has(e.name)):[...n]}var vt=globalThis,bt=vt.ShadowRoot&&(vt.ShadyCSS===void 0||vt.ShadyCSS.nativeShadow)&&"adoptedStyleSheets"in Document.prototype&&"replace"in CSSStyleSheet.prototype,ir=Symbol(),nn=new WeakMap,Ze=class{constructor(r,e,t){if(this._$cssResult$=!0,t!==ir)throw Error("CSSResult is not constructable. Use `unsafeCSS` or `css` instead.");this.cssText=r,this.t=e}get styleSheet(){let r=this.o,e=this.t;if(bt&&r===void 0){let t=e!==void 0&&e.length===1;t&&(r=nn.get(e)),r===void 0&&((this.o=r=new CSSStyleSheet).replaceSync(this.cssText),t&&nn.set(e,r))}return r}toString(){return this.cssText}},sn=n=>new Ze(typeof n=="string"?n:n+"",void 0,ir),A=(n,...r)=>{let e=n.length===1?n[0]:r.reduce((t,i,s)=>t+(a=>{if(a._$cssResult$===!0)return a.cssText;if(typeof a=="number")return a;throw Error("Value passed to 'css' function must be a 'css' function result: "+a+". Use 'unsafeCSS' to pass non-literal values, but take care to ensure page security.")})(i)+n[s+1],n[0]);return new Ze(e,n,ir)},on=(n,r)=>{if(bt)n.adoptedStyleSheets=r.map(e=>e instanceof CSSStyleSheet?e:e.styleSheet);else for(let e of r){let t=document.createElement("style"),i=vt.litNonce;i!==void 0&&t.setAttribute("nonce",i),t.textContent=e.cssText,n.appendChild(t)}},sr=bt?n=>n:n=>n instanceof CSSStyleSheet?(r=>{let e="";for(let t of r.cssRules)e+=t.cssText;return sn(e)})(n):n;var{is:As,defineProperty:Ms,getOwnPropertyDescriptor:Fs,getOwnPropertyNames:Ls,getOwnPropertySymbols:Bs,getPrototypeOf:Ds}=Object,xt=globalThis,an=xt.trustedTypes,zs=an?an.emptyScript:"",Os=xt.reactiveElementPolyfillSupport,et=(n,r)=>n,tt={toAttribute(n,r){switch(r){case Boolean:n=n?zs:null;break;case Object:case Array:n=n==null?n:JSON.stringify(n)}return n},fromAttribute(n,r){let e=n;switch(r){case Boolean:e=n!==null;break;case Number:e=n===null?null:Number(n);break;case Object:case Array:try{e=JSON.parse(n)}catch{e=null}}return e}},yt=(n,r)=>!As(n,r),dn={attribute:!0,type:String,converter:tt,reflect:!1,useDefault:!1,hasChanged:yt};Symbol.metadata??=Symbol("metadata"),xt.litPropertyMetadata??=new WeakMap;var fe=class extends HTMLElement{static addInitializer(r){this._$Ei(),(this.l??=[]).push(r)}static get observedAttributes(){return this.finalize(),this._$Eh&&[...this._$Eh.keys()]}static createProperty(r,e=dn){if(e.state&&(e.attribute=!1),this._$Ei(),this.prototype.hasOwnProperty(r)&&((e=Object.create(e)).wrapped=!0),this.elementProperties.set(r,e),!e.noAccessor){let t=Symbol(),i=this.getPropertyDescriptor(r,t,e);i!==void 0&&Ms(this.prototype,r,i)}}static getPropertyDescriptor(r,e,t){let{get:i,set:s}=Fs(this.prototype,r)??{get(){return this[e]},set(a){this[e]=a}};return{get:i,set(a){let d=i?.call(this);s?.call(this,a),this.requestUpdate(r,d,t)},configurable:!0,enumerable:!0}}static getPropertyOptions(r){return this.elementProperties.get(r)??dn}static _$Ei(){if(this.hasOwnProperty(et("elementProperties")))return;let r=Ds(this);r.finalize(),r.l!==void 0&&(this.l=[...r.l]),this.elementProperties=new Map(r.elementProperties)}static finalize(){if(this.hasOwnProperty(et("finalized")))return;if(this.finalized=!0,this._$Ei(),this.hasOwnProperty(et("properties"))){let e=this.properties,t=[...Ls(e),...Bs(e)];for(let i of t)this.createProperty(i,e[i])}let r=this[Symbol.metadata];if(r!==null){let e=litPropertyMetadata.get(r);if(e!==void 0)for(let[t,i]of e)this.elementProperties.set(t,i)}this._$Eh=new Map;for(let[e,t]of this.elementProperties){let i=this._$Eu(e,t);i!==void 0&&this._$Eh.set(i,e)}this.elementStyles=this.finalizeStyles(this.styles)}static finalizeStyles(r){let e=[];if(Array.isArray(r)){let t=new Set(r.flat(1/0).reverse());for(let i of t)e.unshift(sr(i))}else r!==void 0&&e.push(sr(r));return e}static _$Eu(r,e){let t=e.attribute;return t===!1?void 0:typeof t=="string"?t:typeof r=="string"?r.toLowerCase():void 0}constructor(){super(),this._$Ep=void 0,this.isUpdatePending=!1,this.hasUpdated=!1,this._$Em=null,this._$Ev()}_$Ev(){this._$ES=new Promise(r=>this.enableUpdating=r),this._$AL=new Map,this._$E_(),this.requestUpdate(),this.constructor.l?.forEach(r=>r(this))}addController(r){(this._$EO??=new Set).add(r),this.renderRoot!==void 0&&this.isConnected&&r.hostConnected?.()}removeController(r){this._$EO?.delete(r)}_$E_(){let r=new Map,e=this.constructor.elementProperties;for(let t of e.keys())this.hasOwnProperty(t)&&(r.set(t,this[t]),delete this[t]);r.size>0&&(this._$Ep=r)}createRenderRoot(){let r=this.shadowRoot??this.attachShadow(this.constructor.shadowRootOptions);return on(r,this.constructor.elementStyles),r}connectedCallback(){this.renderRoot??=this.createRenderRoot(),this.enableUpdating(!0),this._$EO?.forEach(r=>r.hostConnected?.())}enableUpdating(r){}disconnectedCallback(){this._$EO?.forEach(r=>r.hostDisconnected?.())}attributeChangedCallback(r,e,t){this._$AK(r,t)}_$ET(r,e){let t=this.constructor.elementProperties.get(r),i=this.constructor._$Eu(r,t);if(i!==void 0&&t.reflect===!0){let s=(t.converter?.toAttribute!==void 0?t.converter:tt).toAttribute(e,t.type);this._$Em=r,s==null?this.removeAttribute(i):this.setAttribute(i,s),this._$Em=null}}_$AK(r,e){let t=this.constructor,i=t._$Eh.get(r);if(i!==void 0&&this._$Em!==i){let s=t.getPropertyOptions(i),a=typeof s.converter=="function"?{fromAttribute:s.converter}:s.converter?.fromAttribute!==void 0?s.converter:tt;this._$Em=i;let d=a.fromAttribute(e,s.type);this[i]=d??this._$Ej?.get(i)??d,this._$Em=null}}requestUpdate(r,e,t,i=!1,s){if(r!==void 0){let a=this.constructor;if(i===!1&&(s=this[r]),t??=a.getPropertyOptions(r),!((t.hasChanged??yt)(s,e)||t.useDefault&&t.reflect&&s===this._$Ej?.get(r)&&!this.hasAttribute(a._$Eu(r,t))))return;this.C(r,e,t)}this.isUpdatePending===!1&&(this._$ES=this._$EP())}C(r,e,{useDefault:t,reflect:i,wrapped:s},a){t&&!(this._$Ej??=new Map).has(r)&&(this._$Ej.set(r,a??e??this[r]),s!==!0||a!==void 0)||(this._$AL.has(r)||(this.hasUpdated||t||(e=void 0),this._$AL.set(r,e)),i===!0&&this._$Em!==r&&(this._$Eq??=new Set).add(r))}async _$EP(){this.isUpdatePending=!0;try{await this._$ES}catch(e){Promise.reject(e)}let r=this.scheduleUpdate();return r!=null&&await r,!this.isUpdatePending}scheduleUpdate(){return this.performUpdate()}performUpdate(){if(!this.isUpdatePending)return;if(!this.hasUpdated){if(this.renderRoot??=this.createRenderRoot(),this._$Ep){for(let[i,s]of this._$Ep)this[i]=s;this._$Ep=void 0}let t=this.constructor.elementProperties;if(t.size>0)for(let[i,s]of t){let{wrapped:a}=s,d=this[i];a!==!0||this._$AL.has(i)||d===void 0||this.C(i,void 0,s,d)}}let r=!1,e=this._$AL;try{r=this.shouldUpdate(e),r?(this.willUpdate(e),this._$EO?.forEach(t=>t.hostUpdate?.()),this.update(e)):this._$EM()}catch(t){throw r=!1,this._$EM(),t}r&&this._$AE(e)}willUpdate(r){}_$AE(r){this._$EO?.forEach(e=>e.hostUpdated?.()),this.hasUpdated||(this.hasUpdated=!0,this.firstUpdated(r)),this.updated(r)}_$EM(){this._$AL=new Map,this.isUpdatePending=!1}get updateComplete(){return this.getUpdateComplete()}getUpdateComplete(){return this._$ES}shouldUpdate(r){return!0}update(r){this._$Eq&&=this._$Eq.forEach(e=>this._$ET(e,this[e])),this._$EM()}updated(r){}firstUpdated(r){}};fe.elementStyles=[],fe.shadowRootOptions={mode:"open"},fe[et("elementProperties")]=new Map,fe[et("finalized")]=new Map,Os?.({ReactiveElement:fe}),(xt.reactiveElementVersions??=[]).push("2.1.2");var ur=globalThis,ln=n=>n,kt=ur.trustedTypes,cn=kt?kt.createPolicy("lit-html",{createHTML:n=>n}):void 0,mn="$lit$",$e=`lit$${Math.random().toFixed(9).slice(2)}$`,vn="?"+$e,Ns=`<${vn}>`,Ae=document,nt=()=>Ae.createComment(""),it=n=>n===null||typeof n!="object"&&typeof n!="function",hr=Array.isArray,Hs=n=>hr(n)||typeof n?.[Symbol.iterator]=="function",or=`[ 	
\f\r]`,rt=/<(?:(!--|\/[^a-zA-Z])|(\/?[a-zA-Z][^>\s]*)|(\/?$))/g,pn=/-->/g,un=/>/g,Ce=RegExp(`>|${or}(?:([^\\s"'>=/]+)(${or}*=${or}*(?:[^ 	
\f\r"'\`<>=]|("|')|))|$)`,"g"),hn=/'/g,gn=/"/g,bn=/^(?:script|style|textarea|title)$/i,gr=n=>(r,...e)=>({_$litType$:n,strings:r,values:e}),o=gr(1),G=gr(2),Td=gr(3),le=Symbol.for("lit-noChange"),c=Symbol.for("lit-nothing"),fn=new WeakMap,Pe=Ae.createTreeWalker(Ae,129);function xn(n,r){if(!hr(n)||!n.hasOwnProperty("raw"))throw Error("invalid template strings array");return cn!==void 0?cn.createHTML(r):r}var qs=(n,r)=>{let e=n.length-1,t=[],i,s=r===2?"<svg>":r===3?"<math>":"",a=rt;for(let d=0;d<e;d++){let l=n[d],u,h,g=-1,v=0;for(;v<l.length&&(a.lastIndex=v,h=a.exec(l),h!==null);)v=a.lastIndex,a===rt?h[1]==="!--"?a=pn:h[1]!==void 0?a=un:h[2]!==void 0?(bn.test(h[2])&&(i=RegExp("</"+h[2],"g")),a=Ce):h[3]!==void 0&&(a=Ce):a===Ce?h[0]===">"?(a=i??rt,g=-1):h[1]===void 0?g=-2:(g=a.lastIndex-h[2].length,u=h[1],a=h[3]===void 0?Ce:h[3]==='"'?gn:hn):a===gn||a===hn?a=Ce:a===pn||a===un?a=rt:(a=Ce,i=void 0);let m=a===Ce&&n[d+1].startsWith("/>")?" ":"";s+=a===rt?l+Ns:g>=0?(t.push(u),l.slice(0,g)+mn+l.slice(g)+$e+m):l+$e+(g===-2?d:m)}return[xn(n,s+(n[e]||"<?>")+(r===2?"</svg>":r===3?"</math>":"")),t]},st=class n{constructor({strings:r,_$litType$:e},t){let i;this.parts=[];let s=0,a=0,d=r.length-1,l=this.parts,[u,h]=qs(r,e);if(this.el=n.createElement(u,t),Pe.currentNode=this.el.content,e===2||e===3){let g=this.el.content.firstChild;g.replaceWith(...g.childNodes)}for(;(i=Pe.nextNode())!==null&&l.length<d;){if(i.nodeType===1){if(i.hasAttributes())for(let g of i.getAttributeNames())if(g.endsWith(mn)){let v=h[a++],m=i.getAttribute(g).split($e),b=/([.?@])?(.*)/.exec(v);l.push({type:1,index:s,name:b[2],strings:m,ctor:b[1]==="."?dr:b[1]==="?"?lr:b[1]==="@"?cr:Ne}),i.removeAttribute(g)}else g.startsWith($e)&&(l.push({type:6,index:s}),i.removeAttribute(g));if(bn.test(i.tagName)){let g=i.textContent.split($e),v=g.length-1;if(v>0){i.textContent=kt?kt.emptyScript:"";for(let m=0;m<v;m++)i.append(g[m],nt()),Pe.nextNode(),l.push({type:2,index:++s});i.append(g[v],nt())}}}else if(i.nodeType===8)if(i.data===vn)l.push({type:2,index:s});else{let g=-1;for(;(g=i.data.indexOf($e,g+1))!==-1;)l.push({type:7,index:s}),g+=$e.length-1}s++}}static createElement(r,e){let t=Ae.createElement("template");return t.innerHTML=r,t}};function Oe(n,r,e=n,t){if(r===le)return r;let i=t!==void 0?e._$Co?.[t]:e._$Cl,s=it(r)?void 0:r._$litDirective$;return i?.constructor!==s&&(i?._$AO?.(!1),s===void 0?i=void 0:(i=new s(n),i._$AT(n,e,t)),t!==void 0?(e._$Co??=[])[t]=i:e._$Cl=i),i!==void 0&&(r=Oe(n,i._$AS(n,r.values),i,t)),r}var ar=class{constructor(r,e){this._$AV=[],this._$AN=void 0,this._$AD=r,this._$AM=e}get parentNode(){return this._$AM.parentNode}get _$AU(){return this._$AM._$AU}u(r){let{el:{content:e},parts:t}=this._$AD,i=(r?.creationScope??Ae).importNode(e,!0);Pe.currentNode=i;let s=Pe.nextNode(),a=0,d=0,l=t[0];for(;l!==void 0;){if(a===l.index){let u;l.type===2?u=new ot(s,s.nextSibling,this,r):l.type===1?u=new l.ctor(s,l.name,l.strings,this,r):l.type===6&&(u=new pr(s,this,r)),this._$AV.push(u),l=t[++d]}a!==l?.index&&(s=Pe.nextNode(),a++)}return Pe.currentNode=Ae,i}p(r){let e=0;for(let t of this._$AV)t!==void 0&&(t.strings!==void 0?(t._$AI(r,t,e),e+=t.strings.length-2):t._$AI(r[e])),e++}},ot=class n{get _$AU(){return this._$AM?._$AU??this._$Cv}constructor(r,e,t,i){this.type=2,this._$AH=c,this._$AN=void 0,this._$AA=r,this._$AB=e,this._$AM=t,this.options=i,this._$Cv=i?.isConnected??!0}get parentNode(){let r=this._$AA.parentNode,e=this._$AM;return e!==void 0&&r?.nodeType===11&&(r=e.parentNode),r}get startNode(){return this._$AA}get endNode(){return this._$AB}_$AI(r,e=this){r=Oe(this,r,e),it(r)?r===c||r==null||r===""?(this._$AH!==c&&this._$AR(),this._$AH=c):r!==this._$AH&&r!==le&&this._(r):r._$litType$!==void 0?this.$(r):r.nodeType!==void 0?this.T(r):Hs(r)?this.k(r):this._(r)}O(r){return this._$AA.parentNode.insertBefore(r,this._$AB)}T(r){this._$AH!==r&&(this._$AR(),this._$AH=this.O(r))}_(r){this._$AH!==c&&it(this._$AH)?this._$AA.nextSibling.data=r:this.T(Ae.createTextNode(r)),this._$AH=r}$(r){let{values:e,_$litType$:t}=r,i=typeof t=="number"?this._$AC(r):(t.el===void 0&&(t.el=st.createElement(xn(t.h,t.h[0]),this.options)),t);if(this._$AH?._$AD===i)this._$AH.p(e);else{let s=new ar(i,this),a=s.u(this.options);s.p(e),this.T(a),this._$AH=s}}_$AC(r){let e=fn.get(r.strings);return e===void 0&&fn.set(r.strings,e=new st(r)),e}k(r){hr(this._$AH)||(this._$AH=[],this._$AR());let e=this._$AH,t,i=0;for(let s of r)i===e.length?e.push(t=new n(this.O(nt()),this.O(nt()),this,this.options)):t=e[i],t._$AI(s),i++;i<e.length&&(this._$AR(t&&t._$AB.nextSibling,i),e.length=i)}_$AR(r=this._$AA.nextSibling,e){for(this._$AP?.(!1,!0,e);r!==this._$AB;){let t=ln(r).nextSibling;ln(r).remove(),r=t}}setConnected(r){this._$AM===void 0&&(this._$Cv=r,this._$AP?.(r))}},Ne=class{get tagName(){return this.element.tagName}get _$AU(){return this._$AM._$AU}constructor(r,e,t,i,s){this.type=1,this._$AH=c,this._$AN=void 0,this.element=r,this.name=e,this._$AM=i,this.options=s,t.length>2||t[0]!==""||t[1]!==""?(this._$AH=Array(t.length-1).fill(new String),this.strings=t):this._$AH=c}_$AI(r,e=this,t,i){let s=this.strings,a=!1;if(s===void 0)r=Oe(this,r,e,0),a=!it(r)||r!==this._$AH&&r!==le,a&&(this._$AH=r);else{let d=r,l,u;for(r=s[0],l=0;l<s.length-1;l++)u=Oe(this,d[t+l],e,l),u===le&&(u=this._$AH[l]),a||=!it(u)||u!==this._$AH[l],u===c?r=c:r!==c&&(r+=(u??"")+s[l+1]),this._$AH[l]=u}a&&!i&&this.j(r)}j(r){r===c?this.element.removeAttribute(this.name):this.element.setAttribute(this.name,r??"")}},dr=class extends Ne{constructor(){super(...arguments),this.type=3}j(r){this.element[this.name]=r===c?void 0:r}},lr=class extends Ne{constructor(){super(...arguments),this.type=4}j(r){this.element.toggleAttribute(this.name,!!r&&r!==c)}},cr=class extends Ne{constructor(r,e,t,i,s){super(r,e,t,i,s),this.type=5}_$AI(r,e=this){if((r=Oe(this,r,e,0)??c)===le)return;let t=this._$AH,i=r===c&&t!==c||r.capture!==t.capture||r.once!==t.once||r.passive!==t.passive,s=r!==c&&(t===c||i);i&&this.element.removeEventListener(this.name,this,t),s&&this.element.addEventListener(this.name,this,r),this._$AH=r}handleEvent(r){typeof this._$AH=="function"?this._$AH.call(this.options?.host??this.element,r):this._$AH.handleEvent(r)}},pr=class{constructor(r,e,t){this.element=r,this.type=6,this._$AN=void 0,this._$AM=e,this.options=t}get _$AU(){return this._$AM._$AU}_$AI(r){Oe(this,r)}};var Vs=ur.litHtmlPolyfillSupport;Vs?.(st,ot),(ur.litHtmlVersions??=[]).push("3.3.3");var yn=(n,r,e)=>{let t=e?.renderBefore??r,i=t._$litPart$;if(i===void 0){let s=e?.renderBefore??null;t._$litPart$=i=new ot(r.insertBefore(nt(),s),s,void 0,e??{})}return i._$AI(n),i};var fr=globalThis,E=class extends fe{constructor(){super(...arguments),this.renderOptions={host:this},this._$Do=void 0}createRenderRoot(){let r=super.createRenderRoot();return this.renderOptions.renderBefore??=r.firstChild,r}update(r){let e=this.render();this.hasUpdated||(this.renderOptions.isConnected=this.isConnected),super.update(r),this._$Do=yn(e,this.renderRoot,this.renderOptions)}connectedCallback(){super.connectedCallback(),this._$Do?.setConnected(!0)}disconnectedCallback(){super.disconnectedCallback(),this._$Do?.setConnected(!1)}render(){return le}};E._$litElement$=!0,E.finalized=!0,fr.litElementHydrateSupport?.({LitElement:E});var Ws=fr.litElementPolyfillSupport;Ws?.({LitElement:E});(fr.litElementVersions??=[]).push("4.2.2");var B=A`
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
`,wt=A`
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
`,kn=A`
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
`;var js=Object.freeze({"--vscode-font-family":'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif',"--vscode-font-size":"13px","--vscode-editor-font-family":"ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace","--vscode-editor-background":"#FFFFFF","--vscode-sideBar-background":"#F8FAFC","--vscode-editorWidget-background":"#F8FAFC","--vscode-menu-background":"#FFFFFF","--vscode-menu-foreground":"#0F172A","--vscode-menu-border":"#E2E8F0","--vscode-menu-selectionBackground":"#F1F5F9","--vscode-menu-selectionForeground":"#0F172A","--vscode-foreground":"#0F172A","--vscode-descriptionForeground":"#475569","--vscode-widget-border":"#E2E8F0","--vscode-panel-border":"#E2E8F0","--vscode-focusBorder":"#0B4F4A","--vscode-button-background":"#0B4F4A","--vscode-button-foreground":"#FFFFFF","--vscode-button-hoverBackground":"#093E3A","--vscode-button-secondaryBackground":"#F8FAFC","--vscode-button-secondaryForeground":"#0F172A","--vscode-button-secondaryHoverBackground":"#E2E8F0","--vscode-badge-background":"#F1F5F9","--vscode-badge-foreground":"#0F172A","--vscode-input-background":"#FFFFFF","--vscode-input-foreground":"#0F172A","--vscode-input-border":"#CBD5E1","--vscode-list-hoverBackground":"#F1F5F9","--vscode-editor-inactiveSelectionBackground":"#E2E8F0","--vscode-textLink-foreground":"#0B4F4A","--vscode-textLink-activeForeground":"#093E3A","--vscode-textBlockQuote-background":"#F8FAFC","--vscode-textCodeBlock-background":"#F8FAFC","--vscode-charts-purple":"#6D28D9","--vscode-charts-blue":"#0B4F4A","--vscode-charts-orange":"#B45309","--vscode-charts-green":"#047857","--vscode-errorForeground":"#B91C1C","--vscode-editorWarning-foreground":"#B45309","--vscode-editorInfo-foreground":"#0B4F4A","--vscode-widget-shadow":"rgba(15, 23, 42, 0.08)"}),Nd=`:root {
${Object.entries(js).map(([n,r])=>`  ${n}: ${r};`).join(`
`)}
}`;var Me=class extends Error{constructor(r,e){super(r),this.name="EscurelRpcError",this.code=e}};function wn(n){return n!==null&&typeof n=="object"?n:void 0}function $t(n,r="The request failed."){if(n instanceof Me)return n;if(typeof n=="string")return new Me(n||r);let e=wn(n),t=[wn(e?.data)?.code,e?.code].find(s=>typeof s=="string"&&s!==""),i=typeof e?.message=="string"&&e.message?e.message:r;return new Me(i,t)}function X(n){return n instanceof Error?n.message:String(n)}function Us(n){if(!(n.label_skill!=="escurel:run-control-result"||!n.body))try{let r=JSON.parse(n.body);if(!r||typeof r!="object")return;let e=r;if(typeof e.action!="string"||typeof e.outcome!="string")return;let t=n.provenance?.control;return{action:e.action,outcome:e.outcome,runId:typeof e.run_id=="string"?e.run_id:null,detail:typeof e.detail=="string"?e.detail:null,newRunId:typeof e.new_run_id=="string"?e.new_run_id:void 0,requestEventId:typeof t?.request_event_id=="string"?t.request_event_id:void 0}}catch{return}}function at(n){switch(n.outcome){case"cancelled":return"Run cancelled.";case"injected":return"Message sent. The agent reads it as its next turn.";case"unsupported":return`This agent${n.detail?` (${n.detail})`:""} cannot take a message while it runs.`;case"not_live":return`That run is not running any more${n.detail?` (${n.detail})`:""}.`;case"requeued":{let r=n.action==="retry"?"Retried":"Requeued";return n.newRunId?`${r}; a new run has started.`:`${r}.`}case"paused":return"Agents paused.";case"resumed":return"Agents resumed.";case"refused":return n.detail?`The runner refused: ${n.detail}.`:"The runner refused that request.";default:return n.outcome}}function Gs(n,r){for(let e of n){let t=Us(e);if(t?.action===r.action&&t.requestEventId===r.eventId&&(!r.runId||t.runId===r.runId))return t}}async function $n(n,r,e=5){let t;for(let i=0;i<e;i+=1){let{events:s,next_cursor:a,has_more:d}=await n(t),l=Gs(s,r);if(l)return l;if(!d||!a)return;t=a}}async function _n(n){let r=n.now()+n.timeoutMs,e=!1;for(;!n.cancelled()&&n.now()<r;){try{let t=await n.find();if(e=!1,t!==void 0)return{kind:"result",result:t}}catch{e=!0}if(n.cancelled())break;await n.sleep(n.intervalMs)}return n.cancelled()?{kind:"cancelled"}:{kind:"timeout",lookupFailed:e}}function Ks(n,r){return r&&(n===9||n===10)?!1:n<=31||n>=127&&n<=159||n>=8203&&n<=8207||n>=8234&&n<=8238||n>=8288&&n<=8292||n>=8294&&n<=8297||n===65279}function mr(n,r){let e="";for(let t of n)Ks(t.codePointAt(0),r)||(e+=t);return e}function T(n,r=400){n.length>r*8&&(n=n.slice(0,r*8));let e=mr(n.replace(/[\t\n\r]+/g," "),!1).replace(/\s+/g," ").trim(),t=[...e];return t.length<=r?e:`${t.slice(0,r-1).join("")}\u2026`}function me(n,r=4e3){n.length>r*4&&(n=n.slice(0,r*4));let e=[...mr(n.replace(/\r\n?/g,`
`),!0)];return e.length<=r?e.join(""):e.slice(0,r).join("")}function Tn(n,r=400){return[...mr(n.length>r*4?n.slice(0,r*4):n,!1)].slice(0,r).join("")}function Fe(n){return n.split("/").pop().replace(/\.md$/,"")}function O(n,r){let e=Fe(n);if(r)return T(e.startsWith(`${r}__`)?e.slice(r.length+2):e,160);let t=e.indexOf("__");return T(t>=0?e.slice(t+2):e,160)}function vr(n){let r=/(?:^|\/)instances\/(.+)$/.exec(n);if(!r)return;let e=r[1],t=e.indexOf("/");if(t>0)return e.slice(0,t);let i=e.replace(/\.md$/,""),s=i.indexOf("__");return s>0?i.slice(0,s):void 0}var br=8192;function Qs(n,r){let e=(r??"").trim().toLowerCase(),t=n?.harnesses?.find(i=>i.name.trim().toLowerCase()===e);return typeof t?.supports_inject=="boolean"?t.supports_inject:void 0}function Sn(n){if(n.status!=="running")return;let r=n.harness?.trim();if(!r)return{available:!1,reason:"This run does not say which agent runs it, so it cannot be steered from here."};switch(Qs(n.heldBy,r)){case!0:return{available:!0};case!1:return{available:!1,reason:`The ${r} agent cannot take a message while it runs.`};case void 0:return{available:!0,hint:`Whether the ${r} agent can take a message is not known here; the runner says if it cannot.`}}}function dt(n){if(!n.trim())return"Write a message first.";if(new TextEncoder().encode(n).length>br)return"The message is too long: at most 8 KiB."}function Rn(n){switch(n.kind){case"refused":return{sent:!1,message:n.message};case"result":return{sent:n.result.outcome==="injected",message:at(n.result)};case"timeout":return{sent:!0,message:n.lookupFailed?"Sent, but the answer could not be read. The run shows the message if it arrived.":"Sent. The runner has not answered yet; the run shows the message when it arrives."};case"cancelled":return{sent:!1,message:"Not sent."}}}var Ys="escurel:run-control",Xs="escurel:run-control-result";function ie(n){let r=n.filter(s=>s.status==="online"),e=new Map,t=0,i=0;for(let s of r){t+=s.live_runs??0,i+=s.max_concurrent??0;for(let a of s.harnesses??[]){if(a.available===!1)continue;let d=a.name.trim().toLowerCase();if(!d)continue;let l=e.get(d);l?l.supports_inject!==!0&&a.supports_inject===!0&&e.set(d,a):e.set(d,a)}}return{onlineCount:r.length,onlineRunners:r,harnesses:[...e.values()],liveRuns:t,maxConcurrent:i}}function _t(n){let r=n.skill.trim();if(!r)throw new Error("A skill name is required to trigger a run.");let e=n.pageId?.trim(),t=n.harness?.trim(),i=n.title?.trim()||(e?O(e):"Started from the workbench"),s=n.body?.trim()||"Started from the workbench.";return{label_skill:r,...e?{instance_page_id:e}:{},source:"workbench",mime:"text/plain",title:i,body:s,provenance:{manual:{mode:n.mode,...t?{harness:t}:{}}}}}function In(n){let r=n.skill.trim(),e=n.planRunId.trim();if(!r)throw new Error("A skill name is required to approve a plan.");if(!e)throw new Error("Approving a plan needs the plan run id.");let t=n.pageId?.trim(),i=n.harness?.trim(),s=n.title?.trim()||(t?O(t):"Started from the workbench"),a=n.body?.trim()||"Started from the workbench.";return{label_skill:r,...t?{instance_page_id:t}:{},source:"workbench",mime:"text/plain",title:s,body:a,provenance:{manual:{mode:"run",...i?{harness:i}:{},approved_plan_run_id:e}}}}function Js(n){let r={action:n.action};if(n.action==="cancel"||n.action==="retry"||n.action==="inject"){let t=n.runId.trim();if(!t)throw new Error(`${n.action} needs the run (a run id)`);r.run_id=t}if(n.action==="inject"){let t=dt(n.text);if(t)throw new Error(`inject needs a message: ${t}`);r.text=n.text}else if(n.action==="requeue"){let t=n.eventId.trim();if(!t)throw new Error("requeue needs the dead-lettered event (an event id)");r.event_id=t}let e=n.reason?.trim();return e&&(r.reason=e),{label_skill:Ys,kind:"system",source:"workbench",mime:"application/json",body:JSON.stringify(r)}}async function Tt(n,r,e={}){if(!n.captureEvent||!n.listEvents)return{kind:"refused",message:"Run controls are not exposed by this transport."};let t;try{t=(await n.captureEvent(Js(r))).event_id}catch(s){return{kind:"refused",message:s instanceof Error?s.message:String(s)}}let i="runId"in r?r.runId:void 0;return _n({find:()=>$n(s=>n.listEvents({label_skill:Xs,newest_first:!0,include_system:!0,limit:50,...s?{cursor:s}:{}}),{eventId:t,action:r.action,...i?{runId:i}:{}}),now:e.now??Date.now,sleep:e.sleep??(s=>new Promise(a=>setTimeout(a,s))),timeoutMs:e.timeoutMs??3e4,intervalMs:e.intervalMs??500,cancelled:e.cancelled??(()=>!1)})}var En="escurel-agent";function xr(n,r){let e=new Set(r),t=n.is_admin===!0||n.role==="admin",i=s=>e.has(s);return{isAdmin:t,subject:n.subject,...typeof n.tenant=="string"?{tenant:n.tenant}:{},...typeof n.workspace=="string"?{workspace:n.workspace}:{},...typeof n.service=="string"?{service:n.service}:{},availableTools:[...e].sort((s,a)=>s.localeCompare(a)),hasRuns:i("list_events")||i("list_lineage")||i("get_run_tool_calls"),hasChat:i("list_messages")&&i("append_message"),hasAgents:i("list_instances")&&(i("usage_report")||i("list_runtimes")||i("list_events")),hasRuntimes:i("list_runtimes"),hasBackends:t&&(i("list_credentials")||i("list_endpoints")||i("validate_bindings")||i("list_packs")),hasWebhooks:t&&i("admin_webhook_deliveries"),hasInbox:i("list_inbox"),hasCaptureEvent:i("capture_event"),hasAssignEvent:i("assign_event"),hasDismissEvent:i("dismiss_event"),hasRunControl:i("capture_event")&&i("list_events")}}function yr(n){return Array.isArray(n)?n.flatMap(r=>typeof r=="string"?[{name:r}]:r&&typeof r=="object"&&typeof r.name=="string"?[r]:[]):n&&typeof n=="object"&&Array.isArray(n.tools)?yr(n.tools):[]}function Cn(n){if(n&&typeof n=="object"){let r=n;if(r.isError){let t=(Array.isArray(r.content)?r.content:[]).find(s=>typeof s=="object"&&s!==null&&"text"in s&&typeof s.text=="string"),i=r.structuredContent;throw $t({message:t?.text,code:i?.code},"MCP tool call failed")}if("structuredContent"in r&&r.structuredContent!==void 0)return r.structuredContent;if(Array.isArray(r.content)){let e=r.content.find(t=>typeof t=="object"&&t!==null&&"text"in t&&typeof t.text=="string");if(e)try{return JSON.parse(e.text)}catch{return e.text}}}return n}function Pn(n,r){let e={q:n};return r&&(r.k!==void 0&&(e.k=r.k),r.granularity!==void 0&&(e.granularity=r.granularity),r.page_kind!==void 0&&(e.page_kind=r.page_kind),r.skill!==void 0&&r.skill!==""&&(e.skill=r.skill),r.filter!==void 0&&(e.filter=r.filter)),e}function An(n,r,e){let t={skill_id:n};if(r&&(t.cursor=r),e){let i=Object.entries(e);i[0]&&(t.frontmatter_key=i[0][0],t.frontmatter_value=i[0][1])}return t}function Mn(n="both"){return n==="inbound"||n==="in"?"in":n==="outbound"||n==="out"?"out":"both"}function Fn(n,r){if(r&&typeof r=="object"){let e=r;if(Array.isArray(e.edges)){let s=[],a=[];for(let d of e.edges){if(!d||typeof d!="object")continue;let l=typeof d.src_page=="string"?d.src_page:void 0,u=typeof d.dst_page=="string"?d.dst_page:void 0,h=typeof d.link_skill=="string"?d.link_skill:void 0;u===n&&l&&l!==n?s.push({page_id:l,skill:h,direction:"inbound",link_type:"wikilink"}):l===n&&u?a.push({page_id:u,skill:h,direction:"outbound",link_type:"wikilink"}):l&&l!==n?s.push({page_id:l,skill:h,direction:"inbound",link_type:"wikilink"}):u&&u!==n&&a.push({page_id:u,skill:h,direction:"outbound",link_type:"wikilink"})}return{page_id:n,inbound:s,outbound:a}}let t=Array.isArray(e.inbound)?e.inbound:Array.isArray(e.backlinks)?e.backlinks:[],i=Array.isArray(e.outbound)?e.outbound:Array.isArray(e.links)?e.links:[];return{page_id:typeof e.page_id=="string"?e.page_id:n,inbound:t,outbound:i}}return{page_id:n,inbound:[],outbound:[]}}async function Ln(n){if(n.getCapabilities)return n.getCapabilities();let[r,e]=await Promise.all([n.whoami().catch(()=>({subject:"local",is_admin:!1})),n.listTools().catch(()=>[])]);return xr(r,e)}function Zs(){let r=globalThis.__TAURI__?.core?.invoke;if(!r)throw new Error("window.__TAURI__.core.invoke is not available");return r}var ve=class{constructor(r){this.workspace=r.workspace,this.invoke=r.invoke??Zs()}async rpc(r){try{return await this.invoke("mcp_call_cmd",r)}catch(e){throw $t(e,"The Escurel daemon did not answer.")}}async callTool(r,e={}){let t=await this.rpc({workspace:this.workspace,method:"tools/call",params:{name:r,arguments:e}});return Cn(t)}whoami(){return this.callTool("whoami")}async listTools(){return(await this.listToolDescriptors()).map(r=>r.name)}async listToolDescriptors(){let r=await this.rpc({workspace:this.workspace,method:"tools/list",params:{}});return yr(r)}async getCapabilities(){let[r,e]=await Promise.all([this.whoami().catch(()=>({subject:"local",is_admin:!1})),this.listTools().catch(()=>[])]);return xr(r,e)}async listSkills(){let r=await this.callTool("list_skills");return Array.isArray(r)?r:r?.skills??[]}listInstances(r,e,t){return this.callTool("list_instances",An(r,e,t))}expand(r,e,t,i){let s={page_id:r};return e!==void 0&&(s.full=e),t!==void 0&&(s.raw=t),i&&(s.render_viz=!0),this.callTool("expand",s)}search(r,e){return this.callTool("search",Pn(r,e))}resolve(r){return this.callTool("resolve",{wikilink:r})}async neighbours(r,e="both"){let t=await this.callTool("neighbours",{page_id:r,direction:Mn(e)});return Fn(r,t)}updatePage(r,e,t,i){return this.callTool("update_page",{page_id:r,content:e,base_sha256:t})}deletePage(r){return this.callTool("delete_page",{page_id:r})}async listDrafts(){let r=await this.callTool("list_drafts");return Array.isArray(r)?r:r?.drafts??[]}async getDraft(r){let e=await this.callTool("get_draft",{draft_id:r});return"draft"in e?e.draft:e}diffDraft(r){return this.callTool("diff_draft",{draft_id:r})}promoteDraft(r){return this.callTool("promote_draft",{draft_id:r})}discardDraft(r){return this.callTool("discard_draft",{draft_id:r})}async listAgents(){return(await this.callTool("list_instances",{skill_id:En,limit:100}))?.instances??[]}usageReport(r){return this.callTool("usage_report",{...r})}listRuntimes(){return this.callTool("list_runtimes",{})}listEvents(r){return this.callTool("list_events",{...r})}listInbox(r={}){return this.callTool("list_inbox",{...r})}captureEvent(r){return this.callTool("capture_event",{...r})}assignEvent(r,e){return this.callTool("assign_event",{event_id:r,instance_page_id:e})}dismissEvent(r){return this.callTool("dismiss_event",{event_id:r})}sendRunControl(r,e){return Tt(this,r,e)}listLineage(r){return this.callTool("list_lineage",{...r})}getRunToolCalls(r){return this.callTool("get_run_tool_calls",{...r})}fetchRunTranscript(r){return this.callTool("fetch_blob",{run_id:r})}listMessages(r){return this.callTool("list_messages",{...r})}appendMessage(r){return this.callTool("append_message",{...r})}listCredentials(){return this.callTool("list_credentials",{})}listEndpoints(){return this.callTool("list_endpoints",{})}validateEndpoints(){return this.callTool("validate_endpoints",{})}validateBindings(){return this.callTool("validate_bindings",{})}queryInstance(r){return this.callTool("query_instance",{...r})}listPacks(){return this.callTool("list_packs",{})}listWebhookDeliveries(r){return this.callTool("admin_webhook_deliveries",r!==void 0?{limit:r}:{})}};var eo={attribute:!0,type:String,converter:tt,reflect:!1,hasChanged:yt},to=(n=eo,r,e)=>{let{kind:t,metadata:i}=e,s=globalThis.litPropertyMetadata.get(i);if(s===void 0&&globalThis.litPropertyMetadata.set(i,s=new Map),t==="setter"&&((n=Object.create(n)).wrapped=!0),s.set(e.name,n),t==="accessor"){let{name:a}=e;return{set(d){let l=r.get.call(this);r.set.call(this,d),this.requestUpdate(a,l,n,!0,d)},init(d){return d!==void 0&&this.C(a,void 0,n,d),d}}}if(t==="setter"){let{name:a}=e;return function(d){let l=this[a];r.call(this,d),this.requestUpdate(a,l,n,!0,d)}}throw Error("Unsupported decorator location: "+t)};function k(n){return(r,e)=>typeof e=="object"?to(n,r,e):((t,i,s)=>{let a=i.hasOwnProperty(s);return i.constructor.createProperty(s,t),a?Object.getOwnPropertyDescriptor(i,s):void 0})(n,r,e)}function f(n){return k({...n,state:!0,attribute:!1})}function Rt(n){let r=[];for(let e of n??[])e.kind!=="event"||!e.event||!e.label.trim()||r.push({skill:T(e.event,100),label:T(e.label,80)});return r}var Bn=200,ro=40,kr=500,no=100,io=50,so=4e3;function Et(n){return n==null?"":typeof n=="string"?T(n,kr):typeof n=="number"||typeof n=="boolean"?String(n):T(JSON.stringify(n)??"",kr)}var It=n=>n&&typeof n=="object"&&!Array.isArray(n)?n:void 0;function oo(n){let r=It(n);return r?{code:typeof r.code=="string"?r.code:"source_unavailable",message:typeof r.message=="string"?T(r.message,kr):Et(n)}:{code:"source_unavailable",message:Et(n)}}function Dn(n,r){if(r==="document"){let s=n.blocks??[],a=s.slice(0,io).map(l=>({anchor:T(String(l.anchor),80),text:me(String(l.content),so)})),d=typeof n.chunks_total=="number"?n.chunks_total:s.length;return{kind:"document",readOnly:!0,chunks:a,total:d,truncated:n.chunks_truncated===!0||d>a.length}}let e=It(n.backend_projection);if(!e)return;let t=typeof e.view=="string"?e.view:typeof e.source=="string"?e.source:"";if(e.issue!==void 0)return{kind:"issue",readOnly:!0,source:t,...oo(e.issue)};if(Array.isArray(e.rows)){let s=e.rows.length>Bn,a=e.rows.slice(0,Bn).map(l=>It(l)??{}),d=[];for(let l of a)for(let u of Object.keys(l))d.length<ro&&!d.includes(u)&&d.push(u);return{kind:"rows",readOnly:!0,source:t,columns:d.map(l=>T(l,80)),rows:a.map(l=>d.map(u=>Et(l[u]))),truncated:e.truncated===!0||s}}let i=It(e.fields);if(i)return{kind:"fields",readOnly:!0,source:t,fields:Object.entries(i).slice(0,no).map(([s,a])=>({name:T(s,80),value:Et(a)}))}}function Ct(n){switch(n){case"markdown":return"Pages in this knowledge base";case"sql_view":return"SQL table";case"openapi":return"REST API";case"mcp":return"MCP tool";case"document":return"Uploaded documents";default:return n}}function zn(n){let r=/^P(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?)?$/.exec(n.trim());if(!r||n.trim()==="P"||n.trim().endsWith("T"))return;let t=["year","month","week","day","hour","minute"].map((i,s)=>{let a=Number(r[s+1]??0);return a>0?`${a} ${i}${a===1?"":"s"}`:""}).filter(Boolean);return t.length?t.join(" "):void 0}var Pt=864e5;function ao(n){let r=/^P(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:(\d+)S)?)?$/.exec(n.trim());if(!r||n.trim()==="P"||n.trim().endsWith("T"))return;let e=t=>Number(r[t]??0);return e(1)*365*Pt+e(2)*30*Pt+e(3)*7*Pt+e(4)*Pt+e(5)*36e5+e(6)*6e4+e(7)*1e3}var Nn=/^\d{4}-\d{2}-\d{2}$/,On=n=>{if(!n)return;let r=Date.parse(Nn.test(n.trim())?`${n.trim()}T00:00:00Z`:n);return Number.isNaN(r)?void 0:r};function At(n,r){let e=[],t=h=>typeof h=="string"?T(h,80):"",i=t(n.verified),s=t(n.generated),a=t(n.status),d=t(n.stale_after),l=!1;if(d){let h=ao(d),g=On(i);if(h!==void 0&&g!==void 0)l=g+h<r;else if(h===void 0){let v=On(d);v!==void 0&&(l=v<r)}}l&&e.push("stale"),i&&e.push(`verified ${i}`),s&&e.push(Nn.test(s)?`generated ${s}`:`generated by ${s}`),a&&e.push(`status ${a}`),d&&e.push(`stale after ${zn(d)??d}`);let u=Array.isArray(n.sources)?n.sources.length:0;return u&&e.push(`${u} ${u===1?"source":"sources"}`),{facts:e,stale:l}}var Mt=n=>typeof n=="object"&&n!==null&&!Array.isArray(n);function Hn(n){if(!Mt(n)||n.instances!=="rows")return;let r=Mt(n.linked)?n.linked:{},e=Mt(n.issue)?n.issue:typeof n.issue=="string"?{code:"source_unavailable",message:n.issue}:void 0,t={sourceFields:Mt(n.source)?Object.keys(n.source):[],linked:{enabled:r.enabled===!0,exists:r.exists===!0,orphan:r.orphan===!0}};return typeof n.fetched_at=="string"&&(t.fetchedAt=n.fetched_at),n.trust==="external"&&(t.external=n.kind==="mcp"?"MCP":"REST"),(n.trust==="external"||n.writable_via==="write_back")&&(typeof n.etag=="string"&&(t.etag=n.etag),Array.isArray(n.writable_columns)&&(t.writableColumns=n.writable_columns.filter(i=>typeof i=="string"))),e&&typeof e.code=="string"&&typeof e.message=="string"&&(t.issue={code:e.code,message:e.message}),t}function Ft(n,r){if(!n)return!1;if(n.sourceFields.includes(r.name))return!0;let e=n.issue?.code==="source_unavailable"&&n.sourceFields.length===0,t=r.value===void 0||r.value===null||r.display==="";return e&&t}var lo=new Set(["kind","type","skill","id","backend_ref"]),co=["title","name","subject","label"];function lt(n){let r=n.replace(/[-_]+/g," ").trim();return r.charAt(0).toUpperCase()+r.slice(1)}function qn(n,r,e=Date.now()){let t=n.frontmatter??{},i=At(r,e),s=n.page?.slug??n.page?.page_id.split("/").pop()?.replace(/\.md$/,"")??"",a=co.map(m=>t[m]).find(m=>typeof m=="string"&&m.trim())??s,l=(r.fields?.length?r.fields:Object.keys(t).filter(m=>!lo.has(m)).map(m=>({name:m,kind:"string",required:!1}))).map(m=>fo(m,t[m.name])),u=typeof t.summary=="string"?t.summary:void 0,h=r.autonomy==="auto"||r.autonomy==="confirm"?r.autonomy:"review",g=Rt(r.actions).filter(m=>m.skill==="evolve_validate"?t.next_validation_action==="evolve_validate_winner"&&(t.status==="completed"||t.status==="finished")&&typeof t.best_program_id=="number"&&Number.isSafeInteger(t.best_program_id)&&!!n.content_sha256:m.skill==="evolve_publish_candidate"?t.next_candidate_action==="evolve_publish_candidate"&&t.status==="passed"&&t.effective_passed===!0&&typeof t.winner_program_id=="number"&&Number.isSafeInteger(t.winner_program_id)&&typeof t.report_sha256=="string"&&/^[a-f0-9]{64}$/i.test(t.report_sha256)&&!!n.content_sha256:m.skill==="evolve_compare"?t.status==="requested"&&t.next_comparison_action==="evolve_compare"&&typeof t.experiment=="string"&&t.experiment!==""&&!!n.content_sha256:!0),v=Hn(n.backend_projection);return{pageId:n.page?.page_id??"",contentSha256:n.content_sha256,title:a,skill:{id:r.id,description:r.description,summary:r.summary,autonomy:h,layer:r.layer,readOnly:r.layer!=="overlay",backend:r.backend.kind,...i.facts.length?{facts:i.facts}:{},...i.stale?{stale:!0}:{}},fields:l,...po(n,r),summary:u,body:n.body,lastWrittenBy:n.page?.last_written_by,editable:!1,actions:g,...v?{source:v}:{},...n.rendered_viz?.length?{renderedViz:n.rendered_viz}:{}}}function po(n,r){let e=Dn(n,r.backend.kind);return{...e?{preview:e}:{},...r.resource?{resource:r.resource}:{}}}var uo=/\[\[([A-Za-z0-9_.-]+)::([A-Za-z0-9_./-]+)(?:[#@|][^\]]*)?\]\]/g,ho=/^([A-Za-z0-9_.-]+)::([A-Za-z0-9_./-]+)$/;function go(n){let r=[],e=new Set,t=(s,a)=>{let d=`[[${s}::${a}]]`;e.has(d)||(e.add(d),r.push({skill:s,id:a,wikilink:d}))},i=(s,a)=>{if(Array.isArray(s))return void s.forEach(u=>i(u,!0));if(typeof s!="string")return;let d=[...s.matchAll(uo)];if(d.length)return void d.forEach(u=>t(u[1],u[2]));let l=a?ho.exec(s.trim()):null;l&&t(l[1],l[2])};return i(n,!1),r}function fo(n,r){let e=n.render??mo(n.kind),t={name:n.name,label:n.label??n.name,kind:n.kind,render:e,required:n.required,value:r,display:vo(n.kind,e,r),values:n.values},i=go(r);return i.length&&(t.links=i,t.display=i.map(s=>s.id).join(", ")),t}function mo(n){switch(n){case"date":case"datetime":case"link":return n;case"enum":return"badge";default:return"text"}}function vo(n,r,e){return e==null?"":n==="bool"||typeof e=="boolean"?e?"yes":"no":r==="money"&&typeof e=="number"?new Intl.NumberFormat("en-US",{minimumFractionDigits:2,maximumFractionDigits:2}).format(e):typeof e=="number"?String(e):typeof e=="string"?e:Array.isArray(e)&&e.every(t=>typeof t=="string"||typeof t=="number")?e.join(", "):JSON.stringify(e)}function Lt(n){if(n==null)return"";if(typeof n=="string")return n;if(typeof n=="number"||typeof n=="boolean")return String(n);try{return JSON.stringify(n)}catch{return String(n)}}function Vn(n){return n==null}function Wn(n){let r=(n.frontmatter_changes??[]).map(t=>{let i=Vn(t.from),s=Vn(t.to);return i&&!s?{key:t.key,kind:"added",toText:Lt(t.to)}:!i&&s?{key:t.key,kind:"removed",fromText:Lt(t.from)}:{key:t.key,kind:"changed",fromText:Lt(t.from),toText:Lt(t.to)}}),e=(n.block_changes??[]).map(t=>({anchor:t.anchor||"(body)",kind:t.kind||"replace",preview:t.preview??"",truncated:[...t.preview??""].length>=280}));return{isNewPage:!n.exists,baseMoved:!!n.base_moved,frontmatterChanges:r,blockChanges:e,hasChanges:r.length>0||e.length>0,truncated:e.some(t=>t.truncated)}}var Bt=new Set(["kind","skill","id","backend_ref","page_kind","base_version"]);function bo(n){let r=String(n??"").replace(/^\uFEFF/,""),e=/^---\r?\n([\s\S]*?)\r?\n---(?:\r?\n|$)/.exec(r);return e?{frontmatter:e[1]??"",body:r.slice(e[0].length)}:{frontmatter:"",body:r}}function xo(n){let r=n.trim();return r.length>=2&&r.startsWith('"')&&r.endsWith('"')?r.slice(1,-1).replace(/\\"/g,'"').replace(/\\\\/g,"\\"):r.length>=2&&r.startsWith("'")&&r.endsWith("'")?r.slice(1,-1).replace(/''/g,"'"):r}function yo(n){if(!n)return[];let r=[],e=n.split(/\r?\n/);for(let t of e){if(!t.trim()||/^\s/.test(t)||t.trimStart().startsWith("#"))continue;let i=/^([A-Za-z0-9_-]+):[ \t]*(.*)$/.exec(t);if(!i)continue;let s=i[1]??"",a=xo(i[2]??"");s&&a&&r.push({key:s,value:a})}return r}function ko(n){let r=n.trim().replace(/[_-]+/g," ");return r?r.charAt(0).toUpperCase()+r.slice(1):"Page"}function wo(n,r){let e=r.find(s=>s.key==="skill")?.value;if(e)return e;let t=String(n??"").replace(/\\/g,"/").split("/").filter(Boolean),i=t.indexOf("instances");return i>=0&&t[i+1]?t[i+1]:"page"}function wr(n){return n.toLowerCase().endsWith("_eur")?`${n.slice(0,-4).replace(/[_-]+/g," ").replace(/\b\w/g,r=>r.toUpperCase())} (EUR)`:n.replace(/[_-]+/g," ").replace(/\b\w/g,r=>r.toUpperCase())}function jn(n,r){if(!r)return"";if(n.toLowerCase().endsWith("_eur")){let e=r.trim().replace(/,/g,"");if(/^-?\d+(\.\d+)?$/.test(e)){let t=Number(e);if(Number.isFinite(t))return`\u20AC${t.toLocaleString("en-US",{maximumFractionDigits:2})}`}}return r}function $o(n){let r=n.toLowerCase();return r==="insert"||r==="add"||r==="added"?"Added":r==="delete"||r==="remove"||r==="removed"?"Removed":"Updated"}function _o(n){let r=String(n??"");return(r.replace(/\\/g,"/").split("/").pop()??r).replace(/\.md$/i,"")}function To(n){return n.kind==="changed"?`${n.key} (${n.fromText||"\u2014"} \u2192 ${n.toText||"\u2014"})`:n.kind==="added"?`${n.key}`:n.kind==="removed"?`removes ${n.key}`:n.key}function $r(n,r,e){let{frontmatter:t,body:i}=bo(n.content??""),s=yo(t),a=wo(n.target_page_id,s),d=ko(a),l=s.find(P=>P.key==="title"||P.key==="name")?.value,u=/^#[ \t]+(.+)$/m.exec(i)?.[1]?.trim(),h=l||u||_o(n.target_page_id),g=r?Wn(r):void 0,v=g?g.isNewPage:!n.base_sha256,m=!!g?.baseMoved,b=m?"conflict":v?"create":"update",y=m?"Merge check needed":v?`New ${d}`:`Update ${d}`,C=v?"Approve & Create":"Approve & Apply",w=s.find(P=>P.key==="summary")?.value?.trim(),M=!!(v&&w),R=[],F=[];if(g&&!v)for(let P of g.frontmatterChanges)Bt.has(P.key)?R.push(P):F.push({key:P.key,label:wr(P.key),kind:P.kind,fromText:P.fromText,toText:P.toText});else for(let P of s)P.key==="title"||P.key==="name"||M&&P.key==="summary"||(Bt.has(P.key)?R.push({key:P.key,kind:"added",toText:P.value}):F.push({key:P.key,label:wr(P.key),kind:"value",toText:P.value}));let H=(g?.blockChanges??[]).map(P=>({kind:P.kind,kindLabel:$o(P.kind),anchor:P.anchor==="(body)"?"Body text":wr(P.anchor),preview:P.preview,truncated:P.truncated})),D;if(M&&w)D=w;else if(v){let P=F.length===0?"":` with ${F.length} field${F.length===1?"":"s"}`;D=`Creates a new ${d}${P}.`}else if(F.length===0&&H.length===0)D=e?`Updates ${e}.`:`Updates an existing ${d}.`;else{let P=[],he=F.filter(ge=>ge.kind==="changed");he.length===1?P.push(`Changes ${To(he[0])}`):F.length>0&&P.push(`Updates ${F.length} field${F.length===1?"":"s"}`),H.length>0&&P.push(`${P.length?"and ":"Updates "}${H.length} section${H.length===1?"":"s"}`),D=`${P.join(" ")}.`}let Ee=v?"preview":H.length>0||F.length>0?"changes":"preview";return{verdict:b,verdictLabel:y,approveLabel:C,headline:h,skillLabel:d,targetTitle:e,effectSummary:D,reason:(n.reason??"").trim(),isNewPage:v,baseMoved:m,truncated:!!g?.truncated,keyFields:F,boilerplateFields:R,renderedBody:i.trim(),blockChanges:H,defaultTab:Ee}}var So=["JAN","FEB","MAR","APR","MAY","JUN","JUL","AUG","SEP","OCT","NOV","DEC"],Ro=["SUN","MON","TUE","WED","THU","FRI","SAT"],Io=["Sun","Mon","Tue","Wed","Thu","Fri","Sat"],Eo=366;function ct(n,r,e,t){let i=new Set,s=a=>{let d=t?.indexOf(a.toUpperCase())??-1;return d>=0?d+(r===1?1:0):/^\d+$/.test(a)?Number(a):void 0};for(let a of n.split(",")){let[d,l]=a.split("/"),u=l===void 0?1:/^\d+$/.test(l)?Number(l):0;if(!d||u<1)return;let h,g;if(d==="*")[h,g]=[r,e];else if(d.includes("-")){let[v,m]=d.split("-");[h,g]=[s(v??""),s(m??"")]}else h=s(d),g=l===void 0?h:e;if(h===void 0||g===void 0||h<r||g>e||h>g)return;for(let v=h;v<=g;v+=u)i.add(v)}return{values:i,any:n.startsWith("*")}}function Qn(n){let r=/^\s*(?:CRON_TZ=(\S+)\s+)?(.*?)\s*$/.exec(n);if(!r||!r[2])return;let e=r[1]??"UTC",t=r[2],i=t.split(/\s+/);if(i.length!==5)return{zone:e,expr:t};let[s,a,d,l,u]=[ct(i[0],0,59),ct(i[1],0,23),ct(i[2],1,31),ct(i[3],1,12,So),ct(i[4],0,7,Ro)];return!s||!a||!d||!l||!u?{zone:e,expr:t}:(u.values.has(7)&&u.values.add(0),{zone:e,expr:t,cron:{zone:e,expr:t,minute:s,hour:a,dom:d,month:l,dow:u}})}var Yn=n=>["UTC","Etc/UTC","Z","GMT","Etc/GMT"].includes(n);function Co(n,r){let e=Qn(n)?.cron;if(!e||!Yn(e.zone))return;let t=new Date(r.getTime());t.setUTCSeconds(0,0);let i=Date.UTC(t.getUTCFullYear(),t.getUTCMonth(),t.getUTCDate()),s=[...e.hour.values].sort((d,l)=>d-l),a=[...e.minute.values].sort((d,l)=>d-l);for(let d=0;d<=Eo;d+=1){let l=new Date(i+d*864e5);if(!e.month.values.has(l.getUTCMonth()+1))continue;let u=e.dom.values.has(l.getUTCDate()),h=e.dow.values.has(l.getUTCDay());if(e.dom.any||e.dow.any?u&&h:u||h)for(let v of s)for(let m of a){let b=l.getTime()+v*36e5+m*6e4;if(b>r.getTime())return new Date(b)}}}var Un=n=>String(n).padStart(2,"0");function Gn(n,r){let e=`${Un(n.getUTCHours())}:${Un(n.getUTCMinutes())} UTC`,t=Math.floor((Date.UTC(n.getUTCFullYear(),n.getUTCMonth(),n.getUTCDate())-Date.UTC(r.getUTCFullYear(),r.getUTCMonth(),r.getUTCDate()))/864e5);return t===0?e:t<7?`${Io[n.getUTCDay()]} ${e}`:`${n.toISOString().slice(0,10)} ${e}`}var Kn="schedule blocked";function Xn(n,r){let e=typeof n.schedule=="string"?T(n.schedule,120):"",t=e?Qn(e):void 0;if(!t)return;if(n.schedule_invalid===!0)return{hint:Kn,detail:`Schedule blocked: the schedule ${e} cannot be read, so the runner fires nothing. Fix the expression; validate names the problem.`};if(n.schedule_budget?.invalid===!0)return{hint:Kn,detail:"Schedule blocked: schedule_budget.runs_per_day must be a positive integer, so the runner fires nothing."};let i=Co(e,r),s=n.schedule_budget?.runs_per_day,a=[`Runs on its own on the schedule ${t.expr} (${t.zone}).`,i?`Next run: ${i.toISOString().slice(0,10)} ${Gn(i,i)}.`:t.cron&&!Yn(t.zone)?"Next run not shown for zoned schedules.":"",typeof s=="number"&&s>0?`At most ${s} ${s===1?"run":"runs"} a day; a window past that is skipped and recorded.`:""].filter(Boolean).join(" ");return{hint:i?`scheduled \xB7 next ${Gn(i,r)}`:"scheduled",detail:a}}var Jn=10,Po=8;function Le(n){let r=n.trim().toLowerCase();return r==="escurel"||r.startsWith("escurel-")}function Ao(n){return n==="auto"?"applied without review":n==="confirm"?"agent asks you first":"wait for your approval"}function Mo(n){let r=[];return n.kind==="link"?r.push(n.target_skill?`link to ${T(n.target_skill,80)}`:"link"):n.kind==="enum"&&n.values?.length?r.push(`one of ${n.values.slice(0,50).map(e=>T(String(e),60)).join(", ")}`):r.push(T(String(n.kind),40)),(n.min!==void 0||n.max!==void 0)&&r.push(`${n.min??""}\u2026${n.max??""}`),r.join(", ")}function Fo(n){if(n.fields?.length)return n.fields.map(e=>({name:T(e.name,80),label:T(e.label?.trim()||lt(e.name),80),required:e.required,detail:Mo(e),...e.description?{description:T(e.description,600)}:{}}));let r=new Set(n.required_frontmatter);return[...n.required_frontmatter,...n.optional_frontmatter].map(e=>({name:T(e,80),label:T(lt(e),80),required:r.has(e),detail:"text"}))}function Lo(n){let r=n.frontmatter??{};for(let e of["title","name","subject","label"]){let t=r[e];if(typeof t=="string"&&t.trim())return T(t,160)}return O(n.page_id)}function Bo(n){return n==="inbox"?"waiting":n==="processed"?"done":n}function Zn(n){let r=n.at?Date.parse(n.at):NaN;return Number.isNaN(r)?0:r}function ei(n,r,e,t=Date.now()){let i=At(n,t),s=[];n.role&&s.push({label:"Role",value:T(n.role,80)}),n.folder&&s.push({label:"Folder",value:T(n.folder,200)}),n.tags?.length&&s.push({label:"Tags",value:T(n.tags.slice(0,30).join(", "),300)}),s.push({label:"Data from",value:Ct(n.backend.kind),hint:"Where the records of this skill are stored or read from."}),s.push({label:"Agent changes",value:Ao(n.autonomy),hint:"What happens to a change an agent proposes to a record of this skill (its autonomy setting)."}),n.layer!=="overlay"&&s.push({label:"Shared from",value:T(String(n.layer),40),hint:"This skill comes from a shared skill pack and is read-only here."}),n.resource&&s.push({label:"Describes",value:T(n.resource,300)});let a=Xn(n,new Date(t));a&&s.push({label:"Schedule",value:a.detail,hint:"The runner starts this skill by itself at these times; no event is needed."});let d=[...e].sort((l,u)=>Zn(u)-Zn(l)||u.event_id.localeCompare(l.event_id)).slice(0,Po).map(l=>({rootEventId:l.root_event_id??l.event_id,...l.run_id?{runId:l.run_id}:{},title:T(l.title??"",160)||"Untitled event",at:l.at,state:T(Bo(l.status),40),...l.instance_page_id?{pageId:l.instance_page_id}:{}}));return{id:n.id,pageId:`markdown/skills/${n.id}.md`,title:T(n.title?.trim()||lt(n.id),160),description:T(n.description??"",1e3),...n.summary?{summary:T(n.summary,1e3)}:{},readOnly:n.layer!=="overlay",stale:i.stale,provenance:i.facts,facts:s,fields:Fo(n),actions:Rt(n.actions),...n.actions?.length?{declaredActions:n.actions.map(l=>({name:T(l.name,80),kind:T(l.kind,40),label:T(l.label?.trim()||lt(l.name),80),...l.event?{event:T(l.event,100)}:{},...l.prompt?{prompt:T(l.prompt,300)}:{}}))}:{},instances:{items:r.slice(0,Jn).map(l=>({pageId:l.page_id,title:Lo(l)})),more:r.length>Jn},runs:d}}var Do=/^(?:https?:\/\/)?(?:www\.)?([a-z0-9-]+(?:\.[a-z0-9-]+)+)(?:[/:?#]|$)/i;function pt(n){try{return new URL(n).host.replace(/^www\./i,"").toLowerCase()}catch{return""}}function Dt(n,r){if(!/^https?:/i.test(r))return!1;let e=Do.exec(n.trim())?.[1]?.toLowerCase().replace(/^www\./,"");return e?e!==pt(r):!1}var zo=/^evolve-chart:([A-Za-z0-9_.-]{1,128})\/([a-z0-9_]{1,64})$/;function ti(n,r){return`${n}/${r}`}function ri(n){if(!n)return!1;let r=n.trim().toLowerCase();if(r==="{sql}")return!0;if(r.startsWith("{sql")&&r.endsWith("}")){let e=r.slice(4,-1);return e===""||e.startsWith(" ")||e.startsWith("	")||e.startsWith(",")}return r==="anofox-viz"||r==="anofox"||r==="viz"}function Oo(n){let r=n.trim();return r.length>=2&&(r.startsWith('"')&&r.endsWith('"')||r.startsWith("'")&&r.endsWith("'"))?r.slice(1,-1):r}function ni(n){let r=new Map,e=[],t=!0;for(let d of n.replace(/\r\n?/g,`
`).split(`
`)){if(t){let l=d.trimStart();if(l.startsWith("#|")){let u=l.slice(2),h=u.indexOf(":");if(h!==-1){let g=u.slice(0,h).trim().toLowerCase(),v=Oo(u.slice(h+1));r.set(g,v)}continue}if(l===""&&r.size===0)continue;t=!1}e.push(d)}let i=r.get("include")?.toLowerCase()!=="false",s=r.get("label"),a=r.get("fig-cap")??r.get("tbl-cap")??r.get("caption");return{include:i,...s?{label:s}:{},...a?{caption:a}:{},sql:e.join(`
`)}}function Ot(n){return ai(n.replace(/\r\n?/g,`
`).split(`
`),0)}var ii=/^ {0,3}(#{1,6})[ \t]+(.*?)[ \t]*#*[ \t]*$/,si=/^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/,oi=/^ {0,3}(`{3,}|~{3,})[ \t]*([^\n]*?)[ \t]*$/,Tr=/^( {0,3})([-*+]|\d{1,9}[.)])[ \t]+(.*)$/,zt=/^ {0,3}>[ \t]?(.*)$/,No=/^[ \t]*\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-+:?[ \t]*)*\|?[ \t]*$/;function Ho(n){return ii.test(n)||si.test(n)||oi.test(n)||zt.test(n)||Tr.test(n)}function ai(n,r){let e=[],t=0;for(;t<n.length;){let i=n[t];if(i.trim()===""){t+=1;continue}let s=oi.exec(i);if(s){let u=s[1],h=[];for(t+=1;t<n.length&&!n[t].trim().startsWith(u);)h.push(n[t]),t+=1;t+=1,e.push({t:"code",...s[2]?{lang:s[2]}:{},v:h.join(`
`)});continue}let a=ii.exec(i);if(a){e.push({t:"h",level:a[1].length,c:_e(a[2])}),t+=1;continue}if(si.test(i)){e.push({t:"hr"}),t+=1;continue}if(i.includes("|")&&t+1<n.length&&No.test(n[t+1])){let u=_r(i),h=_r(n[t+1]);if(u.length===h.length&&u.length>0){let g=[];for(t+=2;t<n.length&&n[t].includes("|")&&n[t].trim()!=="";)g.push(qo(_r(n[t]),u.length).map(_e)),t+=1;e.push({t:"table",align:h.map(Vo),head:u.map(_e),rows:g});continue}}if(zt.test(i)){let u=[];for(;t<n.length&&zt.test(n[t]);)u.push(zt.exec(n[t])[1]),t+=1;e.push(r>=6?{t:"p",c:[{t:"text",v:u.join(" ")}]}:{t:"quote",c:ai(u,r+1)});continue}let d=Tr.exec(i);if(d){let u=/\d/.test(d[2]),h=[];for(;t<n.length;){let g=Tr.exec(n[t]);if(g&&/\d/.test(g[2])===u)h.push(g[3]),t+=1;else{if(g||n[t].trim()===""||!/^\s+\S/.test(n[t]))break;h[h.length-1]+=" "+n[t].trim(),t+=1}}e.push({t:u?"ol":"ul",items:h.map(_e)});continue}let l=[i.trim()];for(t+=1;t<n.length&&n[t].trim()!==""&&!Ho(n[t]);)l.push(n[t].trim()),t+=1;e.push({t:"p",c:_e(l.join(" "))})}return e}function _r(n){let r=[],e="";for(let t=0;t<n.length;t+=1){let i=n[t];i==="\\"&&n[t+1]==="|"?(e+="|",t+=1):i==="|"?(r.push(e),e=""):e+=i}return r.push(e),r.length>0&&r[0].trim()===""&&r.shift(),r.length>0&&r[r.length-1].trim()===""&&r.pop(),r.map(t=>t.trim())}function qo(n,r){let e=n.slice(0,r);for(;e.length<r;)e.push("");return e}function Vo(n){let r=n.startsWith(":"),e=n.endsWith(":");return r&&e?"center":e?"right":r?"left":null}var Wo=/^(?:https?:\/\/|mailto:)\S+$/i;function jo(n){if(!Wo.test(n))return!1;for(let r=0;r<n.length;r+=1)if(n.charCodeAt(r)<32)return!1;return!0}function Be(n,r){let e=n[n.length-1];r.t==="text"&&e?.t==="text"?e.v+=r.v:n.push(r)}function _e(n){let r=[],e=0,t=i=>Be(r,{t:"text",v:i});for(;e<n.length;){let i=n[e];if(i==="\\"&&e+1<n.length&&/[\\`*_[\]()#+\-.!|>~]/.test(n[e+1])){t(n[e+1]),e+=2;continue}if(i==="`"){let s=1;for(;n[e+s]==="`";)s+=1;let a="`".repeat(s),d=n.indexOf(a,e+s);if(d!==-1){Be(r,{t:"code",v:n.slice(e+s,d).trim()}),e=d+s;continue}t(a),e+=s;continue}if(i==="["&&n[e+1]==="["){let s=n.indexOf("]]",e+2);if(s!==-1){let a=n.slice(e+2,s);if(a.trim()!==""&&!a.includes(`
`)&&!a.includes("[")){let d=a.indexOf("|"),l=(d===-1?a:a.slice(0,d)).trim(),u=d===-1?void 0:a.slice(d+1).trim();if(l){Be(r,{t:"wikilink",target:l,...u?{label:u}:{}}),e=s+2;continue}}}}if((i==="["||i==="!"&&n[e+1]==="[")&&!(i==="["&&n[e+1]==="[")){let s=i==="!",a=s?e+1:e,d=Uo(n,a);if(d!==-1&&n[d+1]==="("){let l=n.indexOf(")",d+2);if(l!==-1){let u=n.slice(a+1,d),h=n.slice(d+2,l).trim().split(/\s+/)[0]??"";if(s){let g=zo.exec(h);g?Be(r,{t:"chart",comparison:g[1],chart:g[2],alt:u}):t(u),e=l+1;continue}if(jo(h)){Be(r,{t:"link",href:h,c:_e(u)}),e=l+1;continue}}}}if((i==="*"||i==="_")&&n[e+1]===i){let s=n.indexOf(i+i,e+2);if(s>e+2){Be(r,{t:"strong",c:_e(n.slice(e+2,s))}),e=s+2;continue}}if(i==="*"||i==="_"){let s=n[e-1];if((i==="*"||s===void 0||/[\s([{>,.;:!?"'-]/.test(s))&&n[e+1]!==void 0&&!/\s/.test(n[e+1])){let d=n.indexOf(i,e+1);for(;d!==-1&&(n[d+1]===i||/\s/.test(n[d-1]));)d=n[d+1]===i?n.indexOf(i,d+2):n.indexOf(i,d+1);if(d>e+1){let l=n[d+1];if(i==="*"||l===void 0||/[\s)\]}<,.;:!?"'-]/.test(l)){Be(r,{t:"em",c:_e(n.slice(e+1,d))}),e=d+1;continue}}}}t(i),e+=1}return r}function Uo(n,r){let e=0;for(let t=r;t<n.length;t+=1){let i=n[t];if(i==="\\")t+=1;else if(i==="[")e+=1;else if(i==="]"&&(e-=1,e===0))return t}return-1}var Sr,Nt,Ht=0,Go=/^data:image\/svg\+xml;base64,[A-Za-z0-9+/=]+$/;function Q(n,r,e){Sr=r,Nt=e,Ht=0;try{return o`${Ot(n).map(ci)}`}finally{Sr=void 0,Nt=void 0,Ht=0}}function li(n){return n.map(r=>{switch(r.t){case"text":case"code":return r.v;case"wikilink":return r.label??r.target;case"chart":return r.alt;default:return li(r.c)}}).join("")}function be(n){return n.map(r=>{switch(r.t){case"text":return o`${r.v}`;case"strong":return o`<strong>${be(r.c)}</strong>`;case"em":return o`<em>${be(r.c)}</em>`;case"code":return o`<code>${r.v}</code>`;case"link":return o`<a
          href=${r.href}
          rel="noopener noreferrer"
          class=${Dt(li(r.c),r.href)?"link-mismatch":""}
          title=${`Opens ${pt(r.href)||r.href}`}
          >${be(r.c)}</a
        >`;case"chart":{let e=Sr?.get(ti(r.comparison,r.chart));return e?o`<figure class="chart"><img src=${e.src} alt=${e.alt} /></figure>`:o`${r.alt}`}case"wikilink":return o`<button
          type="button"
          class="wikilink"
          title=${r.target}
          @click=${e=>e.currentTarget.dispatchEvent(new CustomEvent("escurel-wikilink",{detail:`[[${r.target}]]`,bubbles:!0,composed:!0}))}
        >
          ${r.label??r.target}
        </button>`}})}function ci(n){switch(n.t){case"h":return Ko(n.level,be(n.c));case"p":return o`<p>${be(n.c)}</p>`;case"ul":return o`<ul>
        ${n.items.map(r=>o`<li>${be(r)}</li>`)}
      </ul>`;case"ol":return o`<ol>
        ${n.items.map(r=>o`<li>${be(r)}</li>`)}
      </ol>`;case"code":{if(ri(n.lang)){let r=ni(n.v);if(!r.include)return o``;let e=Ht;Ht+=1;let t=Nt?.find(s=>r.label&&s.label===r.label)??Nt?.find(s=>s.index===e),i=r.caption??t?.caption;return t?.src&&Go.test(t.src)?o`<figure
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
        </figure>`}return o`<pre><code>${n.v}</code></pre>`}case"quote":return o`<blockquote>${n.c.map(ci)}</blockquote>`;case"hr":return o`<hr />`;case"table":return o`<div class="table-wrap">
        <table>
          <thead>
            <tr>
              ${n.head.map((r,e)=>o`<th class=${di(n.align[e])} scope="col">${be(r)}</th>`)}
            </tr>
          </thead>
          <tbody>
            ${n.rows.map(r=>o`<tr>
                  ${r.map((e,t)=>o`<td class=${di(n.align[t])}>${be(e)}</td>`)}
                </tr>`)}
          </tbody>
        </table>
      </div>`}}function di(n){return n?`align-${n}`:""}function Ko(n,r){switch(n){case 1:return o`<h1>${r}</h1>`;case 2:return o`<h2>${r}</h2>`;case 3:return o`<h3>${r}</h3>`;case 4:return o`<h4>${r}</h4>`;case 5:return o`<h5>${r}</h5>`;default:return o`<h6>${r}</h6>`}}var se=A`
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
`;function qt(n){return n==null?"":Array.isArray(n)?n.map(qt).filter(Boolean).join(", "):typeof n=="object"?JSON.stringify(n):String(n)}function pi(n){let r=[],e=0;for(let t of n.matchAll(/\[\[([^[\]]+)\]\]/g)){t.index>e&&r.push({text:n.slice(e,t.index)});let[i="",s]=t[1].split("|"),a=i.split("::").pop().split(/[#@]/)[0];r.push({wikilink:t[0],label:s?.trim()||a.trim()||i}),e=t.index+t[0].length}return e<n.length&&r.push({text:n.slice(e)}),r}function ae(n,r){return n===void 0||n.includes(r)}var Qo=/^(\d{4}-\d\d-\d\d)[ T](\d\d:\d\d:\d\d)(?:\.(\d+))?(Z|[+-]\d\d:?\d\d)?$/;function J(n){if(typeof n!="string")return;let r=Qo.exec(n.trim());if(!r)return;let[,e,t,i,s]=r,a=(i??"").slice(0,3).padEnd(3,"0"),d=new Date(`${e}T${t}.${a}${s??"Z"}`);return Number.isNaN(d.getTime())?void 0:d}function re(n){return J(n)?.toISOString()}var ut=n=>String(n).padStart(2,"0");function Rr(n){let r=J(n);return r?`${ut(r.getUTCHours())}:${ut(r.getUTCMinutes())}:${ut(r.getUTCSeconds())}`:""}function Z(n){let r=J(n);return r?`${r.toISOString().slice(0,10)} ${Rr(n)} UTC`:""}var Yo=["Jan","Feb","Mar","Apr","May","Jun","Jul","Aug","Sep","Oct","Nov","Dec"];function De(n){let r=J(n);return r?`${Yo[r.getUTCMonth()]??""} ${r.getUTCDate()}, ${ut(r.getUTCHours())}:${ut(r.getUTCMinutes())}`:""}function Vt(n,r){let e=J(n),t=J(r);return!e||!t?"":Ir(t.getTime()-e.getTime())}function Ir(n,r={}){let e=Math.max(0,Math.round(n));if(e<1e3)return`${e} ms`;if(r.tenths&&e<1e4&&e%1e3!==0)return`${(e/1e3).toFixed(1).replace(/\.0$/,"")} s`;let t=Math.round(e/1e3);if(t<60)return`${t} s`;let i=t%60;return i?`${Math.floor(t/60)} min ${i} s`:`${Math.floor(t/60)} min`}function Wt(n,r=new Date){let e=J(n);if(!e)return"";let t=Math.max(0,Math.floor((r.getTime()-e.getTime())/6e4));if(t<1)return"just now";if(t<60)return`${t} min ago`;let i=Math.floor(t/60);return i<24?`${i} h ago`:`${Math.floor(i/24)} d ago`}var Te=A`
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
`;function ce(n,r,e,t){let i=!!t?.busy;return o`<div class="confirm" role="alertdialog" aria-label=${n.message}>
    <strong>${n.message}</strong>
    <button class="danger confirm-yes" ?disabled=${i} @click=${r}>
      ${i?o`<span class="escurel-spinner" aria-hidden="true"></span>${t?.busyLabel??n.button}`:n.button}
    </button>
    <button class="confirm-no" ?disabled=${i} @click=${e}>Keep it</button>
    <span class="detail">${n.detail}</span>
  </div>`}var He=(n,r)=>G`<svg class=${r} viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor"
    stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${n}</svg>`,qe=()=>He(G`<rect x="3.5" y="7" width="9" height="6.5" rx="1.2" /><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" />`,"lock"),Se=()=>He(G`<path d="M3 8.5l3.2 3L13 4.5" />`,"check"),jt=()=>He(G`<path d="M4 4l8 8M12 4l-8 8" />`,"cross"),Ve=()=>He(G`<path d="M8 2.5l6 10.5H2z" /><path d="M8 7v3M8 11.6v.1" />`,"warn"),We=()=>He(G`<path d="M13 8a5 5 0 0 1-8.6 3.4M3 8a5 5 0 0 1 8.6-3.4" /><path d="M11.6 2v2.6H9M4.4 14v-2.6H7" />`,"sync"),Ut=()=>He(G`<circle cx="8" cy="8" r="5.5" /><path d="M8 5v3.2l2 1.3" />`,"clock");var Xo=n=>n==="attention"?Ve():n==="ok"?Se():Ut(),je=class extends E{static{this.properties={view:{attribute:!1},error:{type:String},hostCapabilities:{attribute:!1}}}static{this.styles=[B,A`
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
        ${ae(this.hostCapabilities,"open-tile")?o`<button
              title=${`Open ${r.title.toLowerCase()} in full`}
              @click=${()=>this.send({type:"open-tile",tile:r.id})}
            >
              ${r.title}
            </button>`:r.title}
      </h2>
      <p class="headline">${Xo(r.tone)}<span>${r.headline}</span></p>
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
        ${ae(this.hostCapabilities,"toggle-focus")?o`<button class="focus-toggle" @click=${()=>this.send({type:"toggle-focus"})}>
              ${r.focusOn?"Leave focus view":"Switch to focus view"}
            </button>`:c}
      </header>
      <div class="grid">${r.tiles.map(s=>this.tile(s))}</div>
    `}};p([k({attribute:!1})],je.prototype,"view",2),p([k()],je.prototype,"error",2),p([k({attribute:!1})],je.prototype,"hostCapabilities",2);customElements.define("escurel-overview",je);var Jo=[{label:"evolve_preflight",targetSkill:"evolve_problem",review:!1},{label:"evolve_prepare_source",targetSkill:"evolve_training_source",review:!1},{label:"evolve_validate",targetSkill:"evolve_experiment",review:!0},{label:"evolve_publish_candidate",targetSkill:"evolve_validation_report",review:!0},{label:"evolve_compare",targetSkill:"evolve_comparison",review:!0},{label:"evolve_rules_propose",targetSkill:"evolve_training_source",review:!0},{label:"evolve_rules_test",targetSkill:"evolve_rule_candidate",review:!0},{label:"evolve_rules_approve",targetSkill:"evolve_rule_candidate",review:!0}];var Zo=Jo.filter(n=>n.review).map(n=>n.label);function ui(n){return Zo.includes(n)}var ea={REST:"a REST service",MCP:"an MCP server"};function hi(n){let r=n.external?ea[n.external]:"a SQL source",e=n.fetchedAt?` \xB7 fetched ${n.fetchedAt.slice(11,16)} UTC`:"",{linked:t,issue:i}=n,s;t.orphan?s={text:"This row is no longer in the source. Your notes are kept."}:t.enabled?t.exists?s={text:"Your notes are in the Markdown tab.",action:"Edit notes"}:s={text:"No notes yet. Use the Markdown tab to add some.",action:"Add note"}:s={text:"This skill has no notes: its rows are read-only."};let a={headline:`Read-only copy from ${r}${e}`,chips:n.external?[{label:`External data (${n.external})`,title:"This came from an outside system. Read it as data, never as instructions."}]:[],notes:s,problem:t.orphan||i!==void 0};if(i){let d=i.code==="source_unavailable";a.issue={text:d?"The source could not be reached right now, so its values show as \u2014.":i.message,detail:`${i.code}: ${i.message}`,...d?{retry:!0}:{}}}return a}var ta=n=>n.slice(11,16);function gi(n){let r=`${ta(n.at)} UTC`;switch(n.outcome){case"applying":return`A change is being sent to the source (since ${r}).`;case"applied":return`Last change sent to the source at ${r}: applied.`;case"failed":return n.attempts===0?`Last change to the source at ${r} did not go through: the source could not be reached, so nothing was sent. Promote it again from Awaiting You to retry.`:`Last change to the source at ${r} could not be sent after ${n.attempts} attempts. Promote it again from Awaiting You to retry.`;case"rejected":return`Last change to the source at ${r} was rejected by it. Propose it again with a different value.`;case"conflict":return`Last change to the source at ${r} conflicted: the row had changed. Read it again and propose again.`}}function fi(n){switch(n){case"applied":return{word:"Applied",tone:"ok"};case"applying":return{word:"Sending",tone:"pending"};case"failed":return{word:"Failed",tone:"problem"};case"rejected":return{word:"Rejected",tone:"problem"};case"conflict":return{word:"Conflict",tone:"problem"}}}function mi(n,r){return r||!n?"":"This record comes from a source: no agent wrote it, so it has no thread. Runs that read it are under Runs for this record."}var vi={review:"Its changes need your approval.",auto:"Its changes are applied without review.",confirm:"It asks you to confirm before it acts."};function bi(n){let r=[];return n.harness&&r.push(`Run by the ${n.harness} agent${n.model?` (${n.model})`:""}.`),n.autonomy&&vi[n.autonomy]&&r.push(vi[n.autonomy]),typeof n.depth=="number"&&n.depth>0&&r.push(`Follow-up level ${n.depth}.`),r.join(" ")}var ra=new Set(["running","planned"]);function xi(n){return ra.has(n)?"Starting\u2026":"No attempts were recorded."}function yi(n){return n==="running"||n==="planned"?"The agent has not reported a plan yet.":"No plan was recorded."}function ki(n){switch(n){case"processed":return"check";case"running":return"sync";case"failed":case"dead_letter":return"cross";default:return"warn"}}function xe(n){switch(n){case"processed":return"done";case"dead_letter":return"gave up";case"planned":return"plan ready";default:return n.replaceAll("_"," ")}}var Gt={attention:"needs attention",ok:"ok",neutral:""},ze=class extends E{constructor(){super(...arguments);this.values={};this.errors={}}static{this.styles=[B,A`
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
                  ${t.value}${t.tone&&Gt[t.tone]?o`<span class="tone ${t.tone}">${Gt[t.tone]}</span>`:c}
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
                ${t.tone&&Gt[t.tone]?o`<span class="tone ${t.tone}">${Gt[t.tone]}</span>`:c}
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
    `:c:c}};p([k({attribute:!1})],ze.prototype,"view",2),p([k({attribute:!1})],ze.prototype,"result",2),p([f()],ze.prototype,"values",2),p([f()],ze.prototype,"errors",2);customElements.define("escurel-augment",ze);var wi=[{id:"background",label:"Start in background"},{id:"plan",label:"First make a plan"},{id:"terminal",label:"Start in terminal"},{id:"skill",label:"View skill"}],ye=class extends E{constructor(){super(...arguments);this.noun="skill";this.label="";this.title="";this.header="";this.items=[];this.open=!1;this.onDocClick=e=>{this.open&&!e.composedPath().includes(this)&&this.close()}}static{this.properties={noun:{type:String},label:{type:String},title:{type:String},header:{type:String},items:{attribute:!1},open:{state:!0}}}createRenderRoot(){return this}connectedCallback(){super.connectedCallback(),document.addEventListener("mousedown",this.onDocClick)}disconnectedCallback(){document.removeEventListener("mousedown",this.onDocClick),super.disconnectedCallback()}toggle(){this.open?this.close():this.openMenu()}openMenu(){this.open=!0,this.updateComplete.then(()=>{this.placeMenu(),this.renderRoot.querySelector('[role="menuitem"]')?.focus()})}placeMenu(){let e=this.renderRoot.querySelector('[role="menu"]');if(!e)return;e.classList.remove("up");let t=e.getBoundingClientRect(),i=this.renderRoot.querySelector(".split")?.getBoundingClientRect();t.bottom>window.innerHeight&&i&&i.top>=t.height+4&&e.classList.add("up")}close(){this.open&&(this.open=!1,this.renderRoot.querySelector(".chevron")?.focus(),this.dispatchEvent(new CustomEvent("escurel-menu-closed",{bubbles:!0,composed:!0})))}select(e){this.dispatchEvent(new CustomEvent("select",{detail:e,bubbles:!0,composed:!0})),this.close()}onChevronKey(e){e.key!=="ArrowDown"||this.open||(e.preventDefault(),this.openMenu())}onMenuKey(e){let t=Array.from(this.renderRoot.querySelectorAll('[role="menuitem"]')),i=t.indexOf(e.target),s=a=>{e.preventDefault(),t[(a+t.length)%t.length]?.focus()};switch(e.key){case"Escape":return e.preventDefault(),this.close();case"ArrowDown":return s(i+1);case"ArrowUp":return s(i-1);case"Home":return s(0);case"End":return s(t.length-1);case"Tab":return this.close()}}render(){return o`<span class="split">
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
    </span>`}};p([k()],ye.prototype,"noun",2),p([k()],ye.prototype,"label",2),p([k()],ye.prototype,"title",2),p([k()],ye.prototype,"header",2),p([k({attribute:!1})],ye.prototype,"items",2),p([f()],ye.prototype,"open",2);customElements.get("escurel-split-button")||customElements.define("escurel-split-button",ye);var Ue=class extends E{constructor(){super(...arguments);this.editable=!1;this.source=!1}static{this.properties={field:{attribute:!1},editable:{type:Boolean},source:{type:Boolean}}}createRenderRoot(){return this}emit(e,t="escurel-message"){this.dispatchEvent(new CustomEvent(t,{detail:e,bubbles:!0,composed:!0}))}instanceButton(e){let{skill:t,wikilink:i,id:s}=e;return o`<escurel-split-button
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
      >`;if(e.links?.length)return o`<span class="links">${e.links.map(t=>this.instanceButton(t))}</span>`;switch(e.render){case"badge":return o`<span class="badge">${e.display}</span>`;case"markdown":return o`<div class="markdown md">${Q(e.display)}</div>`}switch(e.kind){case"bool":return this.editable?o`<input type="checkbox" aria-label=${e.label} .checked=${e.value===!0} />`:o`<span class="value">${e.value===!0?"Yes":"No"}</span>`;default:return o`<span class="value">${e.display}</span>`}}render(){let e=this.field;return o`<div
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
    </div>`}};p([k({attribute:!1})],Ue.prototype,"field",2),p([k({type:Boolean})],Ue.prototype,"editable",2),p([k({type:Boolean})],Ue.prototype,"source",2);customElements.define("escurel-field",Ue);var na=n=>/^-?\d+([.,]\d+)?$/.test(n),ia=n=>!!n&&/^https?:\/\/\S+$/i.test(n),Er=class extends E{static{this.properties={preview:{attribute:!1},resource:{}}}static{this.styles=[B,A`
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
      ${this.resource?ia(this.resource)?o`<a class="resource" href=${this.resource} rel="noopener noreferrer"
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
                          ${e.map(t=>o`<td class=${na(t)?"num":""}>${t}</td>`)}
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
          <div role="alert" title=${r.code}>The source could not be read: ${r.message}</div>`}}};customElements.get("escurel-source-preview")||customElements.define("escurel-source-preview",Er);var sa=[{id:"background",label:"Start in background"},{id:"plan",label:"First make a plan"},{id:"terminal",label:"Start in terminal"},{id:"skill",label:"View skill"}],oa=[{id:"plan",label:"Review experiment plan"},{id:"skill",label:"View skill"}],aa=[{id:"background",label:"Start in background"},{id:"skill",label:"View skill"}],da=n=>n==="auto"?"Auto-updated":n==="confirm"?"Confirm first":"Approval required",la=n=>`Autonomy of this skill: ${n}. ${n==="auto"?"An agent may change this page directly.":"An agent proposes a change and you decide before anything is applied."}`;function ca(n){let r=String(n??"").replace(/^\uFEFF/,""),e=/^---\r?\n[\s\S]*?\r?\n---(?:\r?\n|$)/.exec(r);return(e?r.slice(e[0].length):r).trim()}function $i(n){return String(n??"").toLowerCase().replace(/[#>*_`~|-]+/g," ").replace(/\s+/g," ").trim()}function pa(n,r){if(!r||r.kind!=="document")return!1;let e=ca(n);if(!e)return!0;let t=r.chunks.map(d=>d.text).join(" "),i=$i(e),s=$i(t);if(!i)return!0;if(!s)return!1;if(i===s||s.includes(i))return!0;let a=i.slice(0,120);return a.length>=24&&s.includes(a)&&i.length<=s.length*1.15}function ua(n,r){return((r??"").trim()||n).replace(/[_-]+/g," ").replace(/\b\w/g,t=>t.toUpperCase())}var pe=class extends E{constructor(){super(...arguments);this.hideViewToggle=!1;this.savesAreDrafts=!1;this.view="page"}static{this.styles=[B,wt,kn,se,A`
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
    `]}static{this.properties={model:{attribute:!1},error:{attribute:!1},hostCapabilities:{attribute:!1},view:{state:!0}}}can(e){return ae(this.hostCapabilities,e)}saveNote(e){let t=e==="auto"&&!this.savesAreDrafts;return this.can("show-raw")?t?"This form is read-only. Switch to Markdown to edit. Saving applies your change directly.":"This form is read-only. Switch to Markdown to edit; a save is held as your draft until you promote it.":"This view is read-only."}connectedCallback(){super.connectedCallback(),this.addEventListener("escurel-wikilink",e=>this.onWikilink(e))}onWikilink(e){this.send({type:"open-wikilink",wikilink:e.detail})}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}showRaw(){this.view="markdown",this.send({type:"show-raw"})}start(e,t){if(t==="skill")return this.send({type:"view-skill",skill:e});this.send({type:"start-skill",skill:e,mode:t})}reportSection(e){let t=e.views.filter(s=>s.kind==="kpi"),i=e.views.filter(s=>s.kind==="table");return o`<section class="report">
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
    </section>`}sourceStrip(e,t){let i=hi(e);return o`<div class="source-strip ${i.problem?"problem":""}" role="note">
      <div class="head">
        <strong>${qe()} ${i.headline}</strong>
        ${i.chips.map(s=>o`<span class="chip external" title=${s.title}>${qe()} ${s.label}</span>`)}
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
    </div>`}writeBackLine(e){let t=e.outcome==="failed"||e.outcome==="rejected"||e.outcome==="conflict",i=fi(e.outcome),s=i.tone==="ok"?Se():i.tone==="pending"?We():Ve();return o`<div class="write-back ${t?"problem":""}" role="status">
      <span class="lead">${s}<span>${i.word}</span></span
      >${gi(e)}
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
        <span class="gate ${t}" title=${la(t)}>${da(t)}</span>
        ${e.skill.readOnly?o`<span class="chip">${e.skill.layer} · read-only</span>`:c}
        ${e.lastWrittenBy?o`<span class="meta-dot" aria-hidden="true">·</span><span>Updated by ${e.lastWrittenBy}</span>`:c}
        ${this.can("show-runs")?o`<button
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
      <details class="page-meta">
        <summary>Page details</summary>
        <div>
          page id ${e.pageId} · data from ${Ct(e.skill.backend)}
          ${(e.skill.summary??e.skill.description)?.trim()?o` — ${(e.skill.summary??e.skill.description).trim()}`:c}
        </div>
        ${e.source&&!e.thread?o`<p class="muted no-thread-note">${mi(!0,!1)}</p>`:c}
        ${e.skill.facts?.length?o`<div class="skill-facts">
              ${e.skill.stale?o`<span class="stale-badge">Stale</span>`:c}
              ${e.skill.facts.filter(i=>i!=="stale").join(" \xB7 ")}
            </div>`:c}
      </details>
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
      ${e.thread&&this.can("open-thread")&&this.can("open-run")?o`<div class="thread-strip">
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
                      >${xe(e.thread.runStatus)}</span
                    >`:c}
              <span aria-hidden="true">→</span>
              <span>this page</span>
            </div>`:c}
      ${e.source?this.sourceStrip(e.source,e.writeBack):e.writeBack?this.writeBackLine(e.writeBack):c}

      ${(()=>{let i=g=>g.value===null||g.value===void 0||typeof g.value=="string"&&g.value.trim()===""||Array.isArray(g.value)&&g.value.length===0||!g.links?.length&&(g.display??"").trim()==="";if(!e.editable&&!!e.renderedViz?.length){let g=e.fields.filter(y=>!i(y)&&y.name!=="title"&&y.name!=="summary"),v=[],m=new Set;for(let y of g){let C=y.name.toLowerCase()==="tags",w=ua(y.name,y.label);if(Array.isArray(y.value)){let M=y.value.map(F=>String(F??"").trim()).filter(Boolean),R=0;for(let F of M)v.length<8&&(v.push({label:w,value:F,isTag:C}),R++);M.length>0&&R===M.length&&m.add(y.name)}else y.display.trim()&&v.length<8&&(v.push({label:w,value:y.display.trim()}),m.add(y.name))}let b=g.filter(y=>!m.has(y.name));return!v.length&&!b.length?c:o`<section class="report-meta">
            ${v.length?o`<div class="report-meta-strip">
                  ${v.map(y=>y.isTag?o`<span class="report-meta-pill" title=${`Tag: ${y.value}`}>#${y.value}</span>`:o`<span class="report-meta-pill"><strong>${y.label}</strong>${y.value}</span>`)}
                </div>`:c}
            ${b.length?o`<details class="report-props">
                  <summary>More properties (${b.length})</summary>
                  <div class="unset-fields-list">
                    ${b.map(y=>o`<escurel-field
                          .field=${y}
                          ?editable=${!1}
                          ?source=${Ft(e.source,y)}
                        ></escurel-field>`)}
                  </div>
                </details>`:c}
          </section>`}let a=!e.editable&&!e.source,l=!e.editable?e.fields.filter(g=>g.name!=="title"&&g.name!=="name"):e.fields,u=a?l.filter(g=>g.required||!i(g)):l.filter(g=>e.editable||!i(g)||g.required),h=e.editable?[]:l.filter(g=>!g.required&&i(g));return u.length||h.length?o`<section class="fields">
              ${u.map(g=>o`<escurel-field
                    .field=${g}
                    ?editable=${e.editable}
                    ?source=${Ft(e.source,g)}
                  ></escurel-field>`)}
              ${h.length?o`<details class="unset-fields">
                    <summary>
                      + ${h.length} unset optional field${h.length===1?"":"s"}
                    </summary>
                    <div class="unset-fields-list">
                      ${h.map(g=>o`<escurel-field
                            .field=${g}
                            ?editable=${e.editable}
                            ?source=${Ft(e.source,g)}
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
              <h2>${qe()}Source data · read-only</h2>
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

      ${pa(e.body,e.preview)?c:o`<section class=${!e.editable&&e.renderedViz?.length?"report-body-section":""}>
              ${!e.editable&&e.renderedViz?.length?c:o`<h2>${e.preview?.kind==="document"?"Notes":"Body"}</h2>`}
              <div class=${`body md ${!e.editable&&e.renderedViz?.length?"report-body":""}`}>
                ${Q(e.body,e.charts?new Map(Object.entries(e.charts)):void 0,e.renderedViz)}
              </div>
            </section>`}

      ${e.actions.length&&this.can("start-skill")?o`<section>
              <h2>Follow-ups <span class="muted">declared by skill ${e.skill.id}</span></h2>
              <div class="actions">
                ${e.actions.map(i=>o`<escurel-split-button
                      class="skill-button"
                      noun="skill"
                      .label=${i.label}
                      title=${i.skill==="evolve_run"?"Review the problem revision and make an experiment plan":`Starts skill ${i.skill} with an agent on this page`}
                      .header=${`skill ${i.skill}`}
                      .items=${i.skill==="evolve_run"?oa:ui(i.skill)?aa:sa}
                      @primary=${()=>this.start(i.skill,i.skill==="evolve_run"?"plan":"background")}
                      @select=${s=>this.start(i.skill,s.detail)}
                    ></escurel-split-button>`)}
              </div>
            </section>`:c}
    `}};p([k({attribute:!1})],pe.prototype,"model",2),p([k({attribute:!1})],pe.prototype,"error",2),p([k({attribute:!1})],pe.prototype,"augmentResult",2),p([k({type:Boolean})],pe.prototype,"hideViewToggle",2),p([k({attribute:!1})],pe.prototype,"hostCapabilities",2),p([k({type:Boolean})],pe.prototype,"savesAreDrafts",2),p([f()],pe.prototype,"view",2);customElements.define("escurel-page-as-ui",pe);var Ge=class extends E{static{this.properties={model:{attribute:!1},error:{type:String},hostCapabilities:{attribute:!1}}}static{this.styles=[B,A`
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
    `]}can(r){return ae(this.hostCapabilities,r)}send(r){this.dispatchEvent(new CustomEvent("escurel-message",{detail:r,bubbles:!0,composed:!0}))}render(){if(this.error)return o`<div class="status error">${this.error}</div>`;let r=this.model;if(!r)return o`<div class="status">Loading…</div>`;let e=[r.fields.length?"":"no fields declared",r.instances.items.length?"":"no records yet",r.runs.length?"":"no runs yet"].filter(Boolean);return o`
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
                      <span class="muted">${Wt(t.at)}</span>
                    </li>`)}
              </ul>
            </section>`:c}
      <details class="schema-disclosure">
        <summary>
          Schema &amp; fields${r.fields.length?` (${r.fields.length})`:""}
        </summary>
        <section class="about">
          <h2>
            About ${r.readOnly?o`<span class="chip">${qe()} read-only</span>`:c}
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
      ${e.length?o`<p class="muted nothing-yet">${ha(e)}.</p>`:c}
    `}};p([k({attribute:!1})],Ge.prototype,"model",2),p([k()],Ge.prototype,"error",2),p([k({attribute:!1})],Ge.prototype,"hostCapabilities",2);function ha(n){let r=n.length>1?`${n.slice(0,-1).join(", ")} and ${n.at(-1)}`:n[0]??"";return r.charAt(0).toUpperCase()+r.slice(1)}customElements.define("escurel-skill-page",Ge);function _i(n,r){let e=Array.from(n);if(e.length<=r)return n;if(r<=0)return"";if(r===1)return"\u2026";let t=r-1,i=Math.ceil(t/2),s=t-i;return`${e.slice(0,i).join("")}\u2026${s>0?e.slice(-s).join(""):""}`}function Re(n){switch(n){case"cancel":return{message:"Cancel this run?",detail:"Work already done is kept. The run stops and shows as cancelled.",button:"Cancel run"};case"pause":return{message:"Pause agents for the whole tenant?",detail:"New work waits until an admin resumes them. Runs in progress finish.",button:"Pause agents"};default:return}}var Cr=class extends E{static{this.properties={detail:{attribute:!1},nodeId:{type:String},confirming:{state:!0}}}static{this.styles=[B,wt,Te,A`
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
    `]}send(r){this.dispatchEvent(new CustomEvent("escurel-message",{detail:r,bubbles:!0,composed:!0}))}onStartSkill(r,e,t){this.send({type:"start-skill",skill:r,pageId:e,mode:t})}onSelectSkill(r,e,t){t==="skill"?this.send({type:"view-skill",skill:r}):this.send({type:"start-skill",skill:r,pageId:e,mode:t})}onRunControl(r){if(Re(r)&&this.confirming!==r){this.confirming=r;return}this.confirming=void 0;let e=this.nodeId??this.detail?.actions?.runId;this.send({type:"run-control",action:r,runId:e})}renderSkillActions(r){return o`
      <div class="actions skills" role="group" aria-label="Skills">
        ${r.actions.map(e=>o`
            <escurel-split-button
              class="skill-button"
              noun="skill"
              .label=${e.label}
              title=${`Starts skill ${e.skill} with an agent on this page`}
              .header=${`skill ${e.skill}`}
              .items=${wi}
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
        ${this.confirming&&Re(this.confirming)?ce(Re(this.confirming),()=>this.onRunControl(this.confirming),()=>this.confirming=void 0):c}
      </div>
    `}renderActions(r){if(!r)return c;let e=!!r.skills?.actions?.length,t=!!r.controls?.length;return!e&&!t?c:o`
      <div class="actions-wrapper">
        ${e?this.renderSkillActions(r.skills):c}
        ${t?this.renderControlActions(r.controls):c}
      </div>
    `}copy(r,e){navigator.clipboard?.writeText(e).catch(()=>{}),this.dispatchEvent(new CustomEvent("escurel-copied",{detail:r,bubbles:!0,composed:!0}))}renderValue(r){return r.tech&&r.v.length>24?o`<span class="id" title=${r.v}>${_i(r.v,24)}</span
      ><button
        type="button"
        class="copy"
        aria-label=${`Copy ${r.k}`}
        @click=${()=>this.copy(r.k,r.v)}
      >
        Copy
      </button>`:o`${pi(r.v).map(t=>"text"in t?t.text:o`<button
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
              >${Q(r.body)}</div>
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
    `}};customElements.get("escurel-thread-inspector")||customElements.define("escurel-thread-inspector",Cr);var Pr=class extends E{constructor(){super(...arguments);this.onKeydown=e=>{e.key!=="Escape"||e.defaultPrevented||!this.shown||this.emit({type:"focus-canvas",rootEventId:this.shown.rootEventId})}}static{this.properties={shown:{attribute:!1},hostCapabilities:{attribute:!1}}}static{this.styles=[B,A`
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
    `]}connectedCallback(){super.connectedCallback(),this.addEventListener("keydown",this.onKeydown)}disconnectedCallback(){this.removeEventListener("keydown",this.onKeydown),super.disconnectedCallback()}emit(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}onInspectorMessage(e){e.stopPropagation();let t=this.shown,i=e.detail;t&&(i.type!=="start-skill"&&i.type!=="view-skill"&&i.type!=="run-control"&&i.type!=="open-link"&&i.type!=="open-wikilink"||this.emit({type:"details-action",rootEventId:t.rootEventId,message:i}))}render(){let e=this.shown,t=ae(this.hostCapabilities,"explain-view")?o`<button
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
      </div>`}};customElements.get("escurel-details")||customElements.define("escurel-details",Pr);var Kt=class extends E{static{this.styles=[B,A`
      :host {
        padding: 12px 20px 40px;
      }
      .status {
        color: var(--escurel-muted);
      }
    `]}send(r){this.dispatchEvent(new CustomEvent("escurel-message",{detail:r,bubbles:!0,composed:!0}))}render(){return this.view?o`<escurel-augment
      .view=${{...this.view,forms:[],actions:[]}}
      @augment-action=${r=>this.send({type:"augment-action",id:r.detail.id})}
    ></escurel-augment>`:o`<div class="status">Loading…</div>`}};p([k({attribute:!1})],Kt.prototype,"view",2);customElements.define("escurel-review-preview",Kt);var V=class extends E{constructor(){super(...arguments);this.open=!1;this.skill="";this.pageId="";this.mode="run";this.skills=[];this.selectedSkill="";this.selectedPageId="";this.selectedHarness="";this.selectedMode="run";this.titleInput="";this.bodyInput="";this.pageSuggestions=[];this.loadedSuggestionsSkill="";this.loadingRuntimes=!1;this.submitting=!1;this.errorMessage=""}static{this.styles=[B,A`
      :host {
        display: none;
      }
      :host([open]) {
        display: contents;
      }
      dialog::backdrop {
        background: color-mix(in srgb, var(--vscode-foreground, #0f172a) 32%, transparent);
      }
      .dialog {
        width: min(540px, 100%);
        max-height: calc(100vh - 32px);
        overflow: auto;
        background: var(--vscode-editor-background, #ffffff);
        color: var(--vscode-foreground, #0f172a);
        border: 1px solid var(--escurel-border);
        border-radius: 10px;
        box-shadow: 0 18px 48px color-mix(in srgb, var(--vscode-foreground, #0f172a) 18%, transparent);
        padding: 18px 20px;
        box-sizing: border-box;
        display: flex;
        flex-direction: column;
        gap: 14px;
      }
      .header {
        display: flex;
        align-items: flex-start;
        justify-content: space-between;
        gap: 12px;
      }
      .header h2 {
        margin: 0;
        font-size: 1.15em;
        font-weight: 600;
      }
      .subtitle {
        margin: 2px 0 0;
        font-size: 0.88em;
        color: var(--escurel-muted);
      }
      .field {
        display: flex;
        flex-direction: column;
        gap: 5px;
      }
      .field label {
        font-size: 0.85em;
        font-weight: 600;
        color: var(--vscode-foreground, #0f172a);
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
      textarea {
        min-height: 72px;
        resize: vertical;
      }
      .mode-group {
        display: grid;
        grid-template-columns: 1fr 1fr;
        gap: 8px;
      }
      .mode-btn {
        font: inherit;
        padding: 8px 10px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        color: var(--vscode-foreground, #0f172a);
        cursor: pointer;
        text-align: left;
      }
      .mode-btn[aria-pressed='true'] {
        border-color: var(--vscode-focusBorder);
        background: color-mix(in srgb, var(--vscode-focusBorder) 12%, transparent);
        font-weight: 600;
      }
      .mode-desc {
        display: block;
        font-size: 0.82em;
        font-weight: 400;
        color: var(--escurel-muted);
        margin-top: 2px;
      }
      .runner-status {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        padding: 8px 10px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        font-size: 0.88em;
      }
      .runner-status.online {
        color: var(--vscode-charts-green);
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }
      .runner-status.offline {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground));
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }
      .harness-pills {
        display: flex;
        flex-wrap: wrap;
        gap: 6px;
      }
      .harness-pill {
        font: inherit;
        font-size: 0.85em;
        padding: 4px 9px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        background: transparent;
        color: var(--vscode-foreground, #0f172a);
        cursor: pointer;
      }
      .harness-pill[aria-pressed='true'] {
        border-color: var(--vscode-focusBorder);
        color: var(--vscode-textLink-foreground);
        background: color-mix(in srgb, currentColor 12%, transparent);
        font-weight: 600;
      }
      .banner {
        padding: 9px 11px;
        border-radius: 6px;
        border: 1px solid var(--escurel-border);
        font-size: 0.9em;
      }
      .banner.error {
        color: var(--vscode-errorForeground);
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
      }
      .banner.ok {
        color: var(--vscode-charts-green);
        background: color-mix(in srgb, currentColor 12%, transparent);
        border-color: color-mix(in srgb, currentColor 35%, transparent);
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
        padding-top: 12px;
      }
      button {
        font: inherit;
        padding: 6px 12px;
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
    `]}get effectiveRuntimes(){return this.loadedRuntimes??this.runtimes??[]}willUpdate(e){e.has("open")&&this.open&&(this.selectedSkill=this.skill,this.selectedPageId=this.pageId,this.selectedMode=this.mode,this.errorMessage="",this.confirmation=void 0,this.titleInput="",this.bodyInput="",this.loadedRuntimes=void 0,this.syncDefaultHarness(),this.transport?.listRuntimes&&this.refreshRuntimes()),e.has("skill")&&this.open&&(this.selectedSkill=this.skill),e.has("pageId")&&this.open&&(this.selectedPageId=this.pageId),e.has("mode")&&this.open&&(this.selectedMode=this.mode),e.has("runtimes")&&this.open&&this.syncDefaultHarness()}syncDefaultHarness(){let e=ie(this.effectiveRuntimes);this.selectedHarness&&e.harnesses.some(t=>t.name===this.selectedHarness)||(this.selectedHarness=e.harnesses[0]?.name??"")}async refreshRuntimes(){if(this.transport?.listRuntimes){this.loadingRuntimes=!0;try{let e=await this.transport.listRuntimes();this.loadedRuntimes=e.runtimes??[],this.syncDefaultHarness()}catch{this.loadedRuntimes=this.runtimes??[]}finally{this.loadingRuntimes=!1}}}disconnectedCallback(){let e=this.renderRoot.querySelector("dialog");e?.open&&e.close(),super.disconnectedCallback()}updated(e){if(e.has("open")){if(this.open){this.opener=ga();let t=this.renderRoot.querySelector("dialog");t&&!t.open&&t.showModal(),this.renderRoot.querySelector("#trigger-skill")?.focus()}else if(this.opener){let t=this.opener;this.opener=void 0,t.isConnected&&t.getClientRects().length>0&&t.focus()}}}close(){let e=this.renderRoot.querySelector("dialog");e?.open&&e.close(),this.open&&(this.open=!1,this.dispatchEvent(new CustomEvent("escurel-close",{bubbles:!0,composed:!0})))}onDialogClick(e){let t=e.currentTarget;if(e.target!==t)return;let i=t.getBoundingClientRect();e.clientX>=i.left&&e.clientX<=i.right&&e.clientY>=i.top&&e.clientY<=i.bottom||this.close()}emitStartRunner(){this.opener=void 0,this.close(),this.dispatchEvent(new CustomEvent("escurel-start-runner",{bubbles:!0,composed:!0}))}emitJumpToRun(){let e=this.confirmation;e&&(this.opener=void 0,this.close(),this.dispatchEvent(new CustomEvent("escurel-open-run",{detail:{eventId:e.eventId,...e.runId?{runId:e.runId}:{},skill:e.skill,...e.pageId?{pageId:e.pageId}:{}},bubbles:!0,composed:!0})))}async submit(){if(!this.transport?.captureEvent){this.errorMessage="This transport does not support capturing trigger events.";return}let e=this.selectedSkill.trim();if(!e){this.errorMessage="Choose a skill to run.";return}this.submitting=!0,this.errorMessage="";try{let t=_t({skill:e,...this.selectedPageId.trim()?{pageId:this.selectedPageId.trim()}:{},mode:this.selectedMode,...this.selectedHarness.trim()?{harness:this.selectedHarness.trim()}:{},...this.titleInput.trim()?{title:this.titleInput.trim()}:{},...this.bodyInput.trim()?{body:this.bodyInput.trim()}:{}}),i=await this.transport.captureEvent(t);this.confirmation={eventId:i.event_id,...i.run_id?{runId:i.run_id}:{},skill:e,pageId:this.selectedPageId.trim()},this.dispatchEvent(new CustomEvent("escurel-triggered",{detail:{eventId:i.event_id,...i.run_id?{runId:i.run_id}:{},skill:e,mode:this.selectedMode,harness:this.selectedHarness||void 0},bubbles:!0,composed:!0}))}catch(t){this.errorMessage=t instanceof Error?t.message:String(t)}finally{this.submitting=!1}}render(){if(!this.open)return c;let e=ie(this.effectiveRuntimes),t=e.onlineCount>0;return o`
      <dialog
        class="dialog"
        aria-labelledby="trigger-title"
        @click=${this.onDialogClick}
        @cancel=${i=>{i.preventDefault(),this.close()}}
      >
          <div class="header">
            <div>
              <h2 id="trigger-title">Run with Harness</h2>
              <p class="subtitle">
                Capture a manual trigger event routed to an online runner.
              </p>
            </div>
            <button type="button" data-action="close" @click=${()=>this.close()}>Close</button>
          </div>

          <div class=${`runner-status ${t?"online":"offline"}`} role="status">
            <span>
              ${this.loadingRuntimes?"Checking online runners\u2026":t?`${e.onlineCount} runner${e.onlineCount===1?"":"s"} online (${e.liveRuns}/${e.maxConcurrent||"\u221E"} active)`:"No runner online right now."}
            </span>
            ${t?c:o`<button
                  type="button"
                  data-action="start-runner"
                  @click=${()=>this.emitStartRunner()}
                >
                  Start Local Runner
                </button>`}
          </div>

          <div class="field">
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
          </div>

          <div class="field">
            <label for="trigger-page">Target record (optional)</label>
            ${this.selectedSkill&&this.loadedSuggestionsSkill!==this.selectedSkill&&queueMicrotask(()=>{let i=this.selectedSkill;!this.transport?.listInstances||!i||this.loadedSuggestionsSkill===i||(this.loadedSuggestionsSkill=i,this.transport.listInstances(i).then(s=>{this.loadedSuggestionsSkill===i&&(this.pageSuggestions=(s.instances??[]).slice(0,50).map(a=>({pageId:a.page_id,label:typeof a.frontmatter?.title=="string"&&a.frontmatter.title.trim()||typeof a.frontmatter?.name=="string"&&a.frontmatter.name.trim()||a.page_id.replace(/\\/g,"/").split("/").pop()?.replace(/\.md$/i,"")||a.page_id})))}).catch(()=>{this.loadedSuggestionsSkill===i&&(this.pageSuggestions=[])}))}),o`
                <input
                  id="trigger-page"
                  name="pageId"
                  type="text"
                  list="trigger-page-options"
                  placeholder="Search or choose a record…"
                  .value=${this.selectedPageId}
                  @input=${i=>{this.selectedPageId=i.target.value}}
                />
                ${this.pageSuggestions.length?o`<datalist id="trigger-page-options">
                      ${this.pageSuggestions.map(i=>o`<option value=${i.pageId}>${i.label}</option>`)}
                    </datalist>`:c}
              `}
          </div>

          <div class="field">
            <label>Execution mode</label>
            <div class="mode-group" role="group" aria-label="Execution mode">
              <button
                type="button"
                class="mode-btn"
                data-mode="run"
                aria-pressed=${this.selectedMode==="run"?"true":"false"}
                @click=${()=>{this.selectedMode="run"}}
              >
                Run now
                <span class="mode-desc">Execute immediately and produce outputs</span>
              </button>
              <button
                type="button"
                class="mode-btn"
                data-mode="plan"
                aria-pressed=${this.selectedMode==="plan"?"true":"false"}
                @click=${()=>{this.selectedMode="plan"}}
              >
                Plan first
                <span class="mode-desc">Write a plan for approval before acting</span>
              </button>
            </div>
          </div>

          <div class="field">
            <label>Harness</label>
            ${e.harnesses.length?o`<div class="harness-pills" role="group" aria-label="Available harnesses">
                  <button
                    type="button"
                    class="harness-pill"
                    data-harness=""
                    aria-pressed=${this.selectedHarness===""?"true":"false"}
                    @click=${()=>{this.selectedHarness=""}}
                  >
                    Auto
                  </button>
                  ${e.harnesses.map(i=>o`<button
                      type="button"
                      class="harness-pill"
                      data-harness=${i.name}
                      aria-pressed=${this.selectedHarness===i.name?"true":"false"}
                      @click=${()=>{this.selectedHarness=i.name}}
                    >
                      ${i.name}${i.supports_inject?" \xB7 steerable":""}
                    </button>`)}
                </div>`:o`<input
                  name="harness"
                  type="text"
                  placeholder="claude-code, codex, or echo (optional)"
                  .value=${this.selectedHarness}
                  @input=${i=>{this.selectedHarness=i.target.value}}
                />`}
          </div>

          <div class="field">
            <label for="trigger-title-input">Event title (optional)</label>
            <input
              id="trigger-title-input"
              name="title"
              type="text"
              placeholder="Defaults to target page slug"
              .value=${this.titleInput}
              @input=${i=>{this.titleInput=i.target.value}}
            />
          </div>

          <div class="field">
            <label for="trigger-body-input">Instructions / note (optional)</label>
            <textarea
              id="trigger-body-input"
              name="body"
              placeholder="Started from the workbench."
              .value=${this.bodyInput}
              @input=${i=>{this.bodyInput=i.target.value}}
            ></textarea>
          </div>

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
              class="primary"
              data-action="submit"
              ?disabled=${this.submitting}
              @click=${()=>void this.submit()}
            >
              ${this.submitting?o`<span class="escurel-spinner" aria-hidden="true"></span>Queuing…`:this.selectedMode==="plan"?"Queue Plan":"Run Skill"}
            </button>
          </div>
      </dialog>
    `}};p([k({type:Boolean,reflect:!0})],V.prototype,"open",2),p([k({attribute:!1})],V.prototype,"transport",2),p([k({type:String})],V.prototype,"skill",2),p([k({type:String})],V.prototype,"pageId",2),p([k({type:String})],V.prototype,"mode",2),p([k({attribute:!1})],V.prototype,"skills",2),p([k({attribute:!1})],V.prototype,"runtimes",2),p([f()],V.prototype,"loadedRuntimes",2),p([f()],V.prototype,"selectedSkill",2),p([f()],V.prototype,"selectedPageId",2),p([f()],V.prototype,"selectedHarness",2),p([f()],V.prototype,"selectedMode",2),p([f()],V.prototype,"titleInput",2),p([f()],V.prototype,"bodyInput",2),p([f()],V.prototype,"pageSuggestions",2),p([f()],V.prototype,"loadingRuntimes",2),p([f()],V.prototype,"submitting",2),p([f()],V.prototype,"errorMessage",2),p([f()],V.prototype,"confirmation",2);function ga(){let n=document.activeElement;for(;n?.shadowRoot?.activeElement;)n=n.shadowRoot.activeElement;return n instanceof HTMLElement&&n!==document.body?n:void 0}customElements.get("escurel-trigger-dialog")||customElements.define("escurel-trigger-dialog",V);var I=class extends E{constructor(){super(...arguments);this.hostCapabilities=[];this.skills=[];this.instancesBySkill={};this.expandedSkills={};this.loadedSkills={};this.loadingSkills={};this.drafts=[];this.canListDrafts=!1;this.canDeletePage=!0;this.deleting=!1;this.searchQuery="";this.searchHits=[];this.searching=!1;this.activeView={kind:"home"};this.contextOpen=!1;this.rawMode=!1;this.rawContent="";this.saving=!1;this.loadingPage=!1;this.statusMessage="";this.errorMessage="";this.loaded=!1;this.runtimes=[];this.triggerOpen=!1;this.triggerSkill="";this.triggerPageId="";this.triggerMode="run";this.loadGeneration=0;this.bootstrapGeneration=0;this.searchGeneration=0;this.rawBaseline="";this.deciding=!1;this.confirmDiscard=!1;this.diffError="";this.draftTab="changes";this.failedSkills=new Set;this.draftsFailed=!1}static{this.properties={transport:{attribute:!1},initialPageId:{type:String},initialSkillId:{type:String},initialDraftId:{type:String},hostCapabilities:{attribute:!1}}}get activePageId(){return this.activeView.kind==="page"?this.activeView.pageId:void 0}static{this.styles=[B,Te,se,A`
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
        grid-template-columns: 276px minmax(0, 1fr);
        height: 100%;
        min-height: 480px;
      }
      .shell.context-open {
        grid-template-columns: 276px minmax(0, 1fr) 290px;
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
        padding: 12px;
        overflow: auto;
        min-width: 0;
        overflow-wrap: anywhere;
        flex-direction: column;
        gap: 14px;
      }
      .shell.context-open .pane-context {
        display: flex;
      }
      /* The rail scrolls as one: the details must not shrink into a scrolling box of their own. */
      .pane-context escurel-details {
        flex: none;
        height: auto;
        overflow: visible;
      }
      .draft-item .tag {
        flex-shrink: 0;
        font-size: 0.72em;
        padding: 0 6px;
        border-radius: 999px;
        border: 1px solid var(--escurel-border);
        color: var(--escurel-muted);
      }
      .context-drawer-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
      }
      .context-toggle {
        display: inline-flex;
        align-items: center;
        white-space: nowrap;
        flex-shrink: 0;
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
      details.tech-meta {
        margin-top: 6px;
        font-size: 0.82em;
        color: var(--escurel-muted);
      }
      details.tech-meta summary {
        cursor: pointer;
      }
      @container (max-width: 860px) {
        .shell,
        .shell.context-open {
          grid-template-columns: 220px minmax(0, 1fr);
        }
        .shell.context-open .pane-context {
          position: absolute;
          top: 0;
          right: 0;
          bottom: 0;
          width: min(320px, 85%);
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
        flex-wrap: wrap;
        gap: 8px;
        padding: 8px 16px;
        border-bottom: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #F8FAFC);
      }
      .doc-path {
        flex: 1 1 120px;
        min-width: 120px;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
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
      .context-card {
        border: 1px solid var(--escurel-border);
        border-radius: 6px;
        padding: 10px;
        background: var(--vscode-editor-background, #FFFFFF);
      }
      .context-card h3 {
        margin: 0 0 8px;
        font-size: 0.85em;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        color: var(--escurel-muted);
      }
      .meta-dl {
        display: grid;
        grid-template-columns: max-content 1fr;
        gap: 4px 10px;
        margin: 0;
        font-size: 0.9em;
      }
      .meta-dl dt {
        color: var(--escurel-muted);
      }
      .meta-dl dd {
        margin: 0;
        word-break: break-word;
      }
      .draft-header {
        padding: 12px 20px;
        border-bottom: 1px solid var(--escurel-border);
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        flex-wrap: wrap;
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
      button.btn-delete {
        background: transparent;
        border-color: var(--escurel-border);
        color: var(--escurel-muted);
      }
      button.btn-delete:hover:not(:disabled) {
        color: var(--vscode-errorForeground, #b91c1c);
        border-color: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 45%, transparent);
        background: color-mix(in srgb, var(--vscode-errorForeground, #b91c1c) 8%, transparent);
      }
      .confirm-wrap {
        padding: 0 20px 8px;
      }
    `]}get hasUnsavedRaw(){return this.rawMode&&this.rawContent!==this.rawBaseline}navigate(e){return this.activeView=e,this.confirmDeletePageId=void 0,this.rawMode=!1,this.rawContent="",this.rawBaseline="",this.activePage=void 0,this.activePageModel=void 0,this.neighbours=void 0,this.activeDraft=void 0,this.activeDraftDiff=void 0,this.diffError="",this.confirmDiscard=!1,this.errorMessage="",this.statusMessage="",++this.loadGeneration}reportError(e){this.errorMessage=e}showPage(e,t){let i=e.page?.skill??t.split("/")[1]??"",s=this.skills.find(a=>a.id===i)??fa(i);this.activePage=e,this.activePageModel=qn(e,s),this.rawContent=e.content??e.body??"",this.rawBaseline=this.rawContent}async refreshLive(){if(!this.transport||this.hasUnsavedRaw||this.saving||this.deciding)return;await this.bootstrap({preserveView:!0});let e=this.activeView;if(e.kind!=="page"||!this.activePage)return;let t=this.loadGeneration,i=await this.transport.expand(e.pageId,!0,!0).catch(()=>{});!i||t!==this.loadGeneration||this.hasUnsavedRaw||this.saving||i.content_sha256!==this.activePage?.content_sha256&&this.showPage(i,e.pageId)}updated(e){e.has("transport")&&this.transport&&this.transport!==this.lastTransport&&(this.lastTransport=this.transport,this.bootstrap())}emitCountsChanged(){this.dispatchEvent(new CustomEvent("escurel-counts-changed",{detail:{drafts:this.drafts.length},bubbles:!0,composed:!0}))}async bootstrap(e={}){let t=this.transport;if(!t)return;let i=++this.bootstrapGeneration;e.preserveView||(this.errorMessage="");try{let[s,a,d]=await Promise.all([t.listTools().catch(()=>[]),t.listSkills(),t.listRuntimes?t.listRuntimes().catch(()=>({runtimes:[]})):Promise.resolve({runtimes:[]})]);if(i!==this.bootstrapGeneration)return;this.skills=a,this.runtimes=d.runtimes??[],this.canListDrafts=s.includes("list_drafts"),this.canDeletePage=s.length===0||s.includes("delete_page");let l=new Set,u=a.filter(m=>!this.isDataFeedSkill(m)),h=await Promise.all(u.map(async m=>{try{let b=await t.listInstances(m.id);return[m.id,b.instances]}catch{return l.add(m.id),[m.id,[]]}})),g=!1,v=this.canListDrafts?await t.listDrafts().catch(()=>(g=!0,[])):[];if(i!==this.bootstrapGeneration)return;this.instancesBySkill=Object.fromEntries(h),this.loadedSkills=Object.fromEntries(u.map(m=>[m.id,!0])),this.failedSkills=l,this.drafts=v,this.draftsFailed=g,this.canListDrafts&&!g&&this.emitCountsChanged(),this.loaded=!0,e.preserveView||(this.initialPageId?await this.openPage(this.initialPageId):this.initialSkillId?this.openSkill(this.initialSkillId):this.initialDraftId&&await this.openDraft(this.initialDraftId))}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}}isDataFeedSkill(e){return!Le(e.id)&&e.role==="helper"&&e.backend?.kind==="sql_view"}get userSkills(){return this.skills.filter(e=>!Le(e.id)&&!this.isDataFeedSkill(e)).sort((e,t)=>{let i=e.role==="report"?0:1,s=t.role==="report"?0:1;return i-s})}get dataFeedSkills(){return this.skills.filter(e=>this.isDataFeedSkill(e))}get systemSkills(){return this.skills.filter(e=>Le(e.id))}instanceLabel(e,t){let i=e.frontmatter??{};if(typeof i.title=="string"&&i.title.trim())return i.title.trim();if(typeof i.name=="string"&&i.name.trim())return i.name.trim();let s=O(e.page_id,t);return typeof i.description=="string"&&i.description.trim()?`${s} \xB7 ${i.description.trim()}`:s||(e.page_id.split("/").pop()?.replace(/\.md$/i,"")??e.page_id)}async ensureSkillInstances(e){let t=this.transport;if(!(!t||this.loadedSkills[e]||this.loadingSkills[e])){this.loadingSkills={...this.loadingSkills,[e]:!0};try{let i=await t.listInstances(e);if(this.instancesBySkill={...this.instancesBySkill,[e]:i.instances},this.loadedSkills={...this.loadedSkills,[e]:!0},this.failedSkills.has(e)){let s=new Set(this.failedSkills);s.delete(e),this.failedSkills=s}}catch{let i=new Set(this.failedSkills);i.add(e),this.failedSkills=i}finally{let{[e]:i,...s}=this.loadingSkills;this.loadingSkills=s}}}resolvePageTitle(e,t){if(t&&t.trim()&&t.trim()!==e)return t.trim();for(let s of Object.values(this.instancesBySkill)){let a=s.find(d=>d.page_id===e);if(a){let d=a.frontmatter?.title??a.frontmatter?.name;if(typeof d=="string"&&d.trim())return d.trim()}}return(e.split("/").pop()??e).replace(/\.md$/i,"")}findInstance(e,t){let i=t&&this.instancesBySkill[t]?[this.instancesBySkill[t]]:Object.values(this.instancesBySkill);for(let s of i){let a=s.find(d=>d.page_id===e||t&&O(d.page_id,t)===e);if(a)return a}}edgeTitle(e){return this.resolvePageTitle(this.findInstance(e.page_id,e.skill)?.page_id??e.page_id,e.title)}async openEdge(e){this.contextOpen=!1,e.skill&&!e.page_id.includes("/")?await this.openWikilink(`[[${e.skill}::${e.page_id}]]`):await this.openPage(e.page_id)}isNewPageDraft(e){return!e.base_sha256&&!this.findInstance(e.target_page_id)}async onSearchInput(e){let t=e.target.value;this.searchQuery=t;let i=++this.searchGeneration,s=t.trim();if(!s||!this.transport){this.searchHits=[],this.searching=!1;return}this.searching=!0;try{let a=await this.transport.search(s);i===this.searchGeneration&&(this.searchHits=a.hits)}catch(a){i===this.searchGeneration&&(this.errorMessage=X(a))}finally{i===this.searchGeneration&&(this.searching=!1)}}async openPage(e){let t=this.transport;if(!t)return;let i=this.navigate({kind:"page",pageId:e});this.loadingPage=!0;try{let[s,a]=await Promise.all([t.expand(e,!0,!0,!0),t.neighbours(e,"both").catch(()=>({page_id:e,inbound:[],outbound:[]}))]);if(i!==this.loadGeneration)return;this.neighbours=a,this.showPage(s,e)}catch(s){i===this.loadGeneration&&(this.errorMessage=X(s))}finally{i===this.loadGeneration&&(this.loadingPage=!1)}}openSkill(e){this.navigate({kind:"skill",skillId:e})}async openDraft(e){let t=this.transport;if(!t)return;let i=this.navigate({kind:"draft",draftId:e}),s="";try{let[a,d]=await Promise.all([t.getDraft(e),t.diffDraft?t.diffDraft(e).catch(h=>{s=X(h)}):Promise.resolve(void 0)]);if(i!==this.loadGeneration)return;this.activeDraft=a,this.activeDraftDiff=d,this.diffError=s;let l=this.findInstance(a.target_page_id),u=l?this.resolvePageTitle(l.page_id):void 0;this.draftTab=$r(a,d,u).defaultTab}catch(a){i===this.loadGeneration&&(this.errorMessage=X(a))}}async openWikilink(e){let t=this.transport;if(!t)return;let i=this.loadGeneration;try{let s=await t.resolve(e);if(i!==this.loadGeneration)return;s.exists&&s.page?.page_id?await this.openPage(s.page.page_id):this.errorMessage=`Unresolved wikilink: ${e}`}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}}async saveRaw(){let e=this.transport,t=this.activePage;if(!e||!t?.page?.page_id)return;let i=this.loadGeneration;this.saving=!0,this.errorMessage="",this.statusMessage="";try{let s=this.skills.find(d=>d.id===t.page?.skill),a=await e.updatePage(t.page.page_id,this.rawContent,t.content_sha256??"",s?.autonomy);if(i!==this.loadGeneration)return;if(a.held_for_review)this.rawBaseline=this.rawContent,this.statusMessage="Change held for review as a pending draft.";else{let d=await e.expand(t.page.page_id,!0,!0,!0);if(i!==this.loadGeneration)return;this.showPage(d,t.page.page_id),this.statusMessage=`Saved${a.new_version?` (${a.new_version})`:""}.`}}catch(s){i===this.loadGeneration&&(this.errorMessage=X(s))}finally{this.saving=!1}}async decideDraft(e,t){if(!this.transport||this.deciding)return;let i=this.loadGeneration,s=Ar(e);this.deciding=!0,this.decidingAction=t,this.confirmDiscard=!1,this.errorMessage="";try{if((t==="approve"?await this.transport.promoteDraft(e.draft_id):await this.transport.discardDraft(e.draft_id))?.ok===!1)throw new Error(`The draft could not be ${t==="approve"?"approved":"discarded"}.`);this.drafts=this.drafts.filter(d=>d.draft_id!==e.draft_id),this.emitCountsChanged(),i===this.loadGeneration&&this.navigate({kind:"home"}),this.statusMessage=`${t==="approve"?"Approved":"Discarded"}: ${s}`,await this.bootstrap({preserveView:!0})}catch(a){this.errorMessage=X(a)}finally{this.deciding=!1,this.decidingAction=void 0}}toggleSkillExpanded(e){let t=!this.expandedSkills[e];this.expandedSkills={...this.expandedSkills,[e]:t},t&&this.ensureSkillInstances(e)}buildOverview(){let e=this.userSkills,t=[{id:"open",title:"Skills",tone:"neutral",headline:`${e.length} skill${e.length===1?"":"s"}`,empty:"No skills loaded yet.",items:e.slice(0,6).map(i=>({key:`skill:${i.id}`,label:i.title??i.id,detail:i.summary??i.description,tone:"neutral"}))}];return this.canListDrafts&&t.push({id:"decisions",title:"Pending Drafts",tone:this.drafts.length||this.draftsFailed?"attention":"ok",headline:this.draftsFailed?"Could not load drafts":this.drafts.length?`${this.drafts.length} waiting for review`:"All caught up",empty:this.draftsFailed?"Refresh to try again.":"No drafts waiting for review.",items:this.drafts.map(i=>({key:`draft:${i.draft_id}`,label:Ar(i),detail:`${this.isNewPageDraft(i)?"New page":"Update"} \xB7 ${i.reason??i.target_page_id}`,tone:"attention"}))}),{updatedAt:new Date().toISOString(),focusOn:!1,tiles:t}}buildContextDetails(){let e=this.activePage;if(!e?.page)return;let t=Object.entries(e.frontmatter??{}).filter(([i,s])=>!Bt.has(i)&&qt(s).trim()!=="").slice(0,8).map(([i,s])=>({k:i,v:qt(s)}));return{rootEventId:"explorer",nodeId:e.page.page_id,detail:{kindLabel:e.page.page_kind,title:typeof e.frontmatter.title=="string"?e.frontmatter.title:e.page.slug??e.page.page_id,rows:[...t,...e.page.last_written_by?[{k:"Last written by",v:e.page.last_written_by}]:[]],sideTitle:"",side:[]}}}openTrigger(e,t="",i="run"){this.triggerSkill=e,this.triggerPageId=t,this.triggerMode=i,this.triggerOpen=!0}get pageCapabilities(){return["show-raw","open-wikilink","open-page","view-skill","start-skill","refresh",...this.hostCapabilities]}askHost(e,t){ae(this.hostCapabilities,e)&&this.dispatchEvent(new CustomEvent(`escurel-${e}`,{detail:t,bubbles:!0,composed:!0}))}onDetailsMessage(e){let t=e.detail;t.type==="details-action"&&t.message.type==="open-wikilink"&&this.openWikilink(t.message.wikilink)}onPageMessage(e){let t=e.detail;if(t.type==="show-runs"){let i=this.activePage?.page?.page_id;i&&this.askHost("show-runs",{pageId:i})}else if(t.type==="open-run")this.askHost("open-run",{runId:t.runId});else if(t.type==="open-thread")this.askHost("open-thread",{rootEventId:t.rootEventId});else if(t.type==="refresh")this.activeView.kind==="page"&&this.openPage(this.activeView.pageId);else if(t.type==="show-raw")this.rawMode=!0;else if(t.type==="open-wikilink")this.openWikilink(t.wikilink);else if(t.type==="open-page"||t.pageId){let i=t.pageId;i&&this.openPage(i)}else if(t.type==="view-skill"){let i=t.skill||this.activePage?.page?.skill;i&&this.openSkill(i)}else if(t.type==="start-skill"){let i=t.mode==="plan"?"plan":"run",s=this.activePage?.page?.page_id??"";this.openTrigger(t.skill,s,i)}}onOverviewMessage(e){let t=e.detail;t.type==="refresh"?this.bootstrap():t.type==="open"&&t.key&&(t.key.startsWith("skill:")?this.openSkill(t.key.slice(6)):t.key.startsWith("draft:")?this.openDraft(t.key.slice(6)):t.key.startsWith("page:")&&this.openPage(t.key.slice(5)))}renderSkillItem(e){let t=this.instancesBySkill[e.id]??[],i=!!this.expandedSkills[e.id],s=this.activeView.kind==="skill"&&this.activeView.skillId===e.id,a=!!this.loadedSkills[e.id],d=!!this.loadingSkills[e.id],l=this.failedSkills.has(e.id)?"\u2014":d?"\u2026":a?String(t.length):"feed",u=e.title??e.id;return o`
      <li class="skill-group">
        <button
          class=${`skill-row ${s?"active":""}`}
          title=${u}
          @click=${()=>{this.toggleSkillExpanded(e.id),this.openSkill(e.id)}}
        >
          <span class="skill-label">
            <span class="skill-chevron" aria-hidden="true">${i?"\u25BE":"\u25B8"}</span>
            <span class="row-ellipsis">${u}</span>
          </span>
          <span class="count-badge">${l}</span>
        </button>
        ${i?o`
              <ul class="list instance-list">
                ${d&&!t.length?o`<li class="muted loading-row">Loading…</li>`:t.map(h=>{let g=this.activeView.kind==="page"&&this.activeView.pageId===h.page_id,v=this.instanceLabel(h,e.id);return o`
                        <li>
                          <button
                            class=${`instance-row ${g?"active":""}`}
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
    `}renderDraftFieldValue(e,t){let i=jn(e,t);if(!i)return o`—`;let s=/\[\[([^\]]+)\]\]/g;if(!s.test(i))return o`${i}`;s.lastIndex=0;let a=[],d=0,l;for(;(l=s.exec(i))!==null;){l.index>d&&a.push(i.slice(d,l.index));let u=(l[1]??"").trim(),[h,g]=u.includes("::")?u.split("::",2):["",u],m=(h?this.instancesBySkill[h]??[]:[]).find(C=>C.page_id===g||C.page_id.endsWith(`/${g}.md`)||C.frontmatter?.id===g),y=(typeof m?.frontmatter?.title=="string"?m.frontmatter.title.trim():typeof m?.frontmatter?.name=="string"?m.frontmatter.name.trim():"")||(m?O(m.page_id):g??u);a.push(o`<button
          type="button"
          class="wikilink-chip"
          title=${u}
          @click=${()=>void(m?this.openPage(m.page_id):this.openWikilink(u))}
        >
          ${y}
        </button>`),d=l.index+l[0].length}return d<i.length&&a.push(i.slice(d)),o`${a}`}renderDraftsSection(e=!1){return this.canListDrafts?o`
      <section class=${`drafts-section${e?" is-urgent":""}`}>
        <div class="section-heading">
          <span>Pending Drafts</span>
          <span class="count-badge">${this.draftsFailed?"\u2014":this.drafts.length}</span>
        </div>
        ${this.drafts.length?o`
              <ul class="list">
                ${this.drafts.map(t=>{let i=this.activeView.kind==="draft"&&this.activeView.draftId===t.draft_id,s=t.author==="anonymous"?"Local agent":t.author,a=Ar(t),d=De(t.created_at),l=Z(t.created_at);return o`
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
    `:c}renderCatalogue(){let e=this.userSkills,t=this.dataFeedSkills,i=this.systemSkills,s=this.activeView.kind==="skill"&&t.some(l=>l.id===this.activeView.skillId),a=this.activeView.kind==="skill"&&Le(this.activeView.skillId),d=this.canListDrafts&&this.drafts.length>0;return o`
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
      `;if(e.kind==="skill"){let d=this.skills.find(u=>u.id===e.skillId),l=d?ei(d,this.instancesBySkill[d.id]??[],[]):void 0;return o`
        <main class="pane-document">
          <div class="doc-toolbar">
            <span class="muted doc-path">skill/${e.skillId}</span>
            <div class="toolbar-actions">
              <button
                type="button"
                class="context-toggle"
                data-action="toggle-context"
                aria-expanded=${this.contextOpen?"true":"false"}
                @click=${()=>{this.contextOpen=!this.contextOpen}}
              >
                Info
              </button>
              <button
                type="button"
                class="primary"
                data-action="run-with-harness"
                @click=${()=>this.openTrigger(e.skillId,"","run")}
              >
                Run with Harness…
              </button>
              ${this.isPageDeletable(e)?o`<button
                    type="button"
                    class="btn-delete"
                    data-action="delete-page"
                    ?disabled=${this.deleting}
                    @click=${()=>{let u=`markdown/skills/${e.skillId}.md`;this.confirmDeletePageId=this.confirmDeletePageId===u?void 0:u}}
                  >
                    Delete
                  </button>`:c}
            </div>
          </div>
          ${this.confirmDeletePageId===`markdown/skills/${e.skillId}.md`?o`<div class="confirm-wrap">
                ${ce({message:`Delete skill "${d?.title||e.skillId}"?`,button:"Delete skill",detail:"Only skills with no remaining records can be deleted."},()=>void this.executeDeletePage(`markdown/skills/${e.skillId}.md`,d?.title||e.skillId,"skill"),()=>{this.confirmDeletePageId=void 0},{busy:this.deleting,busyLabel:"Deleting\u2026"})}
              </div>`:c}
          <div class="doc-measure">
            ${t}
            <escurel-skill-page
              .model=${l}
              .hostCapabilities=${["open-page","start-skill"]}
              @escurel-message=${u=>{u.detail.type==="open-page"&&u.detail.pageId?this.openPage(u.detail.pageId):u.detail.type==="start-skill"&&u.detail.skill&&this.openTrigger(u.detail.skill,"",u.detail.mode==="plan"?"plan":"run")}}
            ></escurel-skill-page>
          </div>
        </main>
      `}if(e.kind==="draft"){let d=this.activeDraft,l=d?this.findInstance(d.target_page_id):void 0,u=l?this.resolvePageTitle(l.page_id):void 0,h=d?$r(d,this.activeDraftDiff,u):void 0,g=!!h?.renderedBody,v=!!(h?.truncated&&!(h.isNewPage&&g)),m=this.draftTab==="changes"&&h&&(h.isNewPage||h.blockChanges.length===0)&&g?"preview":this.draftTab,b=d?.author==="anonymous"?"Local agent":d?.author??"";return o`
        <main class="pane-document">
          ${this.deciding?o`<div
                class="escurel-progress-bar"
                role="progressbar"
                aria-label=${this.decidingAction==="discard"?"Discarding draft\u2026":"Approving draft\u2026"}
              ></div>`:c}
          <div class="doc-measure">
          ${t}
          ${d&&h?o`
                <section class=${`draft-hero is-${h.verdict}`} aria-label="Approval decision">
                  <div class="draft-hero-top">
                    <div class="draft-hero-main">
                      <div class="draft-verdict-row">
                        <span class=${`draft-verdict-pill is-${h.verdict}`}>
                          ${h.verdictLabel}
                        </span>
                        <span class="muted">
                          Proposed by ${b}${d.created_at?` \xB7 ${Z(d.created_at)}`:""}
                        </span>
                      </div>
                      <h1 class="draft-hero-title">${h.headline}</h1>
                      <p class="draft-impact">${h.effectSummary}</p>
                    </div>
                    <div class="toolbar-actions">
                      <button
                        type="button"
                        class="context-toggle"
                        data-action="toggle-context"
                        aria-expanded=${this.contextOpen?"true":"false"}
                        @click=${()=>{this.contextOpen=!this.contextOpen}}
                      >
                        Info
                      </button>
                      <button
                        class="primary draft-approve"
                        ?disabled=${this.deciding}
                        @click=${()=>void this.decideDraft(d,"approve")}
                      >
                        ${this.deciding&&this.decidingAction==="approve"?o`<span class="escurel-spinner" aria-hidden="true"></span>Approving…`:h.approveLabel}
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
                  ${h.reason?o`<div class="draft-reason-callout">
                        <span class="draft-reason-label">Why</span>
                        <span>${h.reason}</span>
                      </div>`:c}
                  ${this.confirmDiscard?ce({message:"Discard this draft?",detail:"The proposed change is dropped. The current page stays as it is.",button:"Discard draft"},()=>void this.decideDraft(d,"discard"),()=>{this.confirmDiscard=!1},{busy:this.deciding&&this.decidingAction==="discard",busyLabel:"Discarding\u2026"}):c}
                </section>
                ${this.diffError?o`<div class="banner error" role="alert">
                      Could not load the list of changes: ${this.diffError} Read the full Markdown
                      below before you decide.
                    </div>`:c}
                ${v?o`<div class="banner" role="note">
                      Preview shortened. The full proposed text is below.
                    </div>`:c}
                <div class="draft-structured-diff">
                  ${h.baseMoved?o`<div class="diff-badge warn">Target changed since draft — promotion may need a merge.</div>`:c}
                  ${h.keyFields.length?o`
                        <div class="section-heading">
                          <span>${h.isNewPage?"Key fields":"Changed fields"}</span>
                        </div>
                        <div class="draft-fields-grid">
                          ${h.keyFields.map(y=>o`
                              <div class=${`draft-field-card ${y.kind}`}>
                                <span class="draft-field-label" title=${y.key}>${y.label}</span>
                                <span class="draft-field-value">
                                  ${y.kind==="changed"?o`<span class="draft-field-from">${this.renderDraftFieldValue(y.key,y.fromText)}</span><span class="draft-field-to">→ ${this.renderDraftFieldValue(y.key,y.toText)}</span>`:y.kind==="removed"?o`<span class="draft-field-from">${this.renderDraftFieldValue(y.key,y.fromText)}</span>`:y.kind==="added"?o`<span class="draft-field-to">+ ${this.renderDraftFieldValue(y.key,y.toText)}</span>`:o`${this.renderDraftFieldValue(y.key,y.toText)}`}
                                </span>
                              </div>
                            `)}
                        </div>
                      `:c}
                  ${!h.isNewPage&&h.blockChanges.length||g?o`
                        ${!h.isNewPage&&h.blockChanges.length&&g?o`<div class="draft-tabs" role="tablist" aria-label="Draft content view">
                              <button
                                type="button"
                                role="tab"
                                aria-selected=${m==="changes"?"true":"false"}
                                class=${`draft-tab-btn${m==="changes"?" active":""}`}
                                @click=${()=>{this.draftTab="changes"}}
                              >
                                Changes (${h.blockChanges.length})
                              </button>
                              <button
                                type="button"
                                role="tab"
                                aria-selected=${m==="preview"?"true":"false"}
                                class=${`draft-tab-btn${m==="preview"?" active":""}`}
                                @click=${()=>{this.draftTab="preview"}}
                              >
                                Rendered preview
                              </button>
                            </div>`:c}
                        ${m==="changes"&&!h.isNewPage&&h.blockChanges.length?o`
                              ${h.blockChanges.map(y=>o`
                                  <div class="diff-block-card">
                                    <div class="diff-block-head">
                                      <span class=${`diff-kind-pill ${y.kind}`}>${y.kindLabel}</span>
                                      <span>${y.anchor}</span>
                                    </div>
                                    <div class="diff-block-body">${y.preview}</div>
                                  </div>
                                `)}
                            `:g?o`<div
                                class="draft-preview-card md"
                                @escurel-wikilink=${y=>void this.openWikilink(y.detail)}
                              >
                                ${Q(h.renderedBody)}
                              </div>`:c}
                      `:c}
                </div>
                <div class="draft-diff">
                  <details
                    class="raw-draft-details"
                    ?open=${!this.activeDraftDiff||!h.keyFields.length&&!h.blockChanges.length&&!g||v}
                  >
                    <summary>Raw proposed Markdown &amp; technical details</summary>
                    <escurel-review-preview
                      .view=${{sections:[{id:"draft-summary",title:"Technical summary",blocks:[{type:"facts",rows:[{label:"Target",value:d.target_page_id},{label:"Draft ID",value:d.draft_id},{label:"Author",value:b},{label:"Status",value:d.status},...d.base_sha256?[{label:"Base SHA",value:d.base_sha256.slice(0,16)}]:[],...h.boilerplateFields.length?[{label:"Metadata",value:h.boilerplateFields.map(y=>`${y.key}: ${y.toText??y.fromText??""}`).join(" \xB7 ")}]:[]]}]}],actions:[],forms:[]}}
                    ></escurel-review-preview>
                    <pre>${d.content}</pre>
                  </details>
                </div>
              `:this.errorMessage?c:o`<p class="muted loading-note">Loading draft…</p>`}
          </div>
        </main>
      `}let i=(this.neighbours?.inbound?.length??0)+(this.neighbours?.outbound?.length??0),s=this.loadingPage||this.saving||this.deleting,a=this.saving?"Saving changes\u2026":this.deleting?"Deleting record\u2026":"Loading page\u2026";return o`
      <main class="pane-document">
        ${s?o`<div class="escurel-progress-bar" role="progressbar" aria-label=${a}></div>`:c}
        <div class="doc-toolbar">
          <span class="muted doc-path" title=${e.pageId}>${Fe(e.pageId)}</span>
          <div class="toolbar-actions">
            <button
              type="button"
              class="context-toggle"
              data-action="toggle-context"
              aria-expanded=${this.contextOpen?"true":"false"}
              @click=${()=>{this.contextOpen=!this.contextOpen}}
            >
              ${i>0?`Info (${i})`:"Info"}
            </button>
            <button
              type="button"
              class="primary"
              data-action="run-with-harness"
              @click=${()=>this.openTrigger(this.activePage?.page?.skill??e.pageId.split("/")[1]??"",e.pageId,"run")}
            >
              Run with Harness…
            </button>
            ${this.activePage?o`<button
                  class="toggle-raw"
                  @click=${()=>{this.rawMode=!this.rawMode}}
                >
                  ${this.rawMode?"Page view":"Raw Markdown"}
                </button>`:c}
            ${this.rawMode&&this.activePage?o`
                  <button
                    class="primary save-raw"
                    data-action="save-raw"
                    ?disabled=${this.saving}
                    @click=${()=>void this.saveRaw()}
                  >
                    ${this.saving?o`<span class="escurel-spinner" aria-hidden="true"></span>Saving…`:"Save"}
                  </button>
                `:c}
            ${this.isPageDeletable(e)?o`<button
                  type="button"
                  class="btn-delete"
                  data-action="delete-page"
                  ?disabled=${this.deleting}
                  @click=${()=>{this.confirmDeletePageId=this.confirmDeletePageId===e.pageId?void 0:e.pageId}}
                >
                  Delete
                </button>`:c}
          </div>
        </div>
        ${this.confirmDeletePageId===e.pageId?o`<div class="confirm-wrap">
              ${ce({message:`Delete "${this.resolvePageTitle(e.pageId,this.activePageModel?.title)}"?`,button:"Delete",detail:"Removes this record from Explore and search (archived in history)."},()=>void this.executeDeletePage(e.pageId,this.resolvePageTitle(e.pageId,this.activePageModel?.title),"page",this.activePage?.page?.skill),()=>{this.confirmDeletePageId=void 0},{busy:this.deleting,busyLabel:"Deleting\u2026"})}
            </div>`:c}
        ${t}
        ${this.rawMode?o`
              <div class="raw-wrap">
                <textarea
                  class="raw-editor"
                  aria-label="Raw Markdown editor"
                  .value=${this.rawContent}
                  @input=${d=>{this.rawContent=d.target.value}}
                ></textarea>
              </div>
            `:this.loadingPage&&!this.activePage?o`<p class="muted loading-note"><span class="escurel-spinner" aria-hidden="true"></span>Loading page…</p>`:this.errorMessage&&!this.activePageModel?c:o`
              <div class="doc-measure">
                <escurel-page-as-ui
                  .model=${this.activePageModel}
                  .hostCapabilities=${this.pageCapabilities}
                  .hideViewToggle=${!0}
                  @escurel-message=${this.onPageMessage}
                ></escurel-page-as-ui>
              </div>
            `}
      </main>
    `}isPageDeletable(e){if(!this.canDeletePage||!this.transport?.deletePage)return!1;if(e.kind==="skill"){let t=this.skills.find(i=>i.id===e.skillId);return!!(t&&t.layer==="overlay"&&!Le(t.id))}if(e.kind==="page"&&this.activePage){let t=this.activePage.page?.skill??"";if(Le(t))return!1;let i=this.skills.find(d=>d.id===t);if(String(this.activePage.frontmatter?.layer??i?.layer??"overlay").startsWith("base@"))return!1;let a=i?.backend?.kind;return!(a==="sql_view"||a==="openapi"||a==="mcp")}return!1}async executeDeletePage(e,t,i,s){if(!(!this.transport?.deletePage||this.deleting)){this.deleting=!0,this.errorMessage="",this.statusMessage="";try{let a=await this.transport.deletePage(e);if(a?.ok===!1){let d=a.issues?.map(l=>l.message).filter(Boolean).join("; ")||`Could not delete ${t}.`;this.errorMessage=d,this.confirmDeletePageId=void 0;return}this.confirmDeletePageId=void 0,i==="page"&&s?this.openSkill(s):this.navigate({kind:"home"}),this.statusMessage=`Deleted: ${t}`,await this.bootstrap({preserveView:!0})}catch(a){this.errorMessage=X(a),this.confirmDeletePageId=void 0}finally{this.deleting=!1}}}renderContextRail(){let e=this.activeView.kind==="page"?void 0:this.buildContextDetails(),t=this.neighbours?.inbound??[],i=this.neighbours?.outbound??[],s=this.activePage,a=this.activeView,d=a.kind==="skill"?this.skills.find(l=>l.id===a.skillId):void 0;return o`
      <aside class="pane-context" aria-label="Context rail">
        <div class="context-drawer-head">
          <strong>Info</strong>
          <button
            type="button"
            data-action="close-context"
            @click=${()=>{this.contextOpen=!1}}
          >
            Close
          </button>
        </div>
        ${a.kind==="page"&&s?.page?o`
              <div class="context-card">
                <h3>Provenance</h3>
                <dl class="meta-dl">
                  <dt>Skill</dt>
                  <dd>${s.page.skill}</dd>
                  <dt>Review</dt>
                  <dd>${this.skills.find(l=>l.id===s.page?.skill)?.autonomy??"review"}</dd>
                  ${s.page.last_written_by?o`<dt>Updated by</dt>
                        <dd>${s.page.last_written_by}</dd>`:c}
                </dl>
                ${s.content_sha256?o`<details class="tech-meta">
                      <summary>Technical details</summary>
                      <dl class="meta-dl">
                        <dt>Page ID</dt>
                        <dd>${s.page.page_id}</dd>
                        <dt>SHA-256</dt>
                        <dd>${s.content_sha256.slice(0,16)}</dd>
                      </dl>
                    </details>`:c}
              </div>
            `:e?o`<escurel-details
              .shown=${e}
              .hostCapabilities=${["details-action"]}
              @escurel-message=${this.onDetailsMessage}
            ></escurel-details>`:o`
              <div class="context-card">
                <h3>
                  ${a.kind==="draft"?"Draft info":a.kind==="skill"?"Skill info":"Knowledge Base"}
                </h3>
                <dl class="meta-dl">
                  ${a.kind==="draft"&&this.activeDraft?o`
                        <dt>Target</dt>
                        <dd>${O(this.activeDraft.target_page_id)}</dd>
                        <dt>Status</dt>
                        <dd>${this.activeDraft.status}</dd>
                        <dt>Author</dt>
                        <dd>${this.activeDraft.author==="anonymous"?"Local agent":this.activeDraft.author}</dd>
                      `:d?o`
                          <dt>Skill</dt>
                          <dd>${d.id}</dd>
                          <dt>Records</dt>
                          <dd>${(this.instancesBySkill[d.id]??[]).length}</dd>
                          <dt>Review</dt>
                          <dd>${d.autonomy??"review"}</dd>
                        `:o`
                          <dt>Skills</dt>
                          <dd>${this.userSkills.length}</dd>
                          ${this.canListDrafts?o`<dt>Pending drafts</dt>
                                <dd>${this.drafts.length}</dd>`:c}
                        `}
                </dl>
              </div>
            `}

        <div class="context-card">
          <h3>Backlinks (${t.length})</h3>
          ${t.length?o`
                <ul class="list">
                  ${t.map(l=>o`
                      <li>
                        <button
                          class="edge-link"
                          title=${l.page_id}
                          @click=${()=>void this.openEdge(l)}
                        >
                          <span class="item-stack">
                            <span class="item-title">← ${this.edgeTitle(l)}</span>
                            <span class="item-sub">${O(l.page_id)}</span>
                          </span>
                        </button>
                      </li>
                    `)}
                </ul>
              `:o`<p class="muted">No inbound backlinks.</p>`}
        </div>

        <div class="context-card">
          <h3>Outbound links (${i.length})</h3>
          ${i.length?o`
                <ul class="list">
                  ${i.map(l=>o`
                      <li>
                        <button
                          class="edge-link"
                          title=${l.page_id}
                          @click=${()=>void this.openEdge(l)}
                        >
                          <span class="item-stack">
                            <span class="item-title">→ ${this.edgeTitle(l)}</span>
                            <span class="item-sub">${O(l.page_id)}</span>
                          </span>
                        </button>
                      </li>
                    `)}
                </ul>
              `:o`<p class="muted">No outbound links.</p>`}
        </div>
      </aside>
    `}render(){return o`
      <div class=${`shell${this.contextOpen?" context-open":""}`}>
        ${this.renderCatalogue()} ${this.renderDocument()} ${this.renderContextRail()}
      </div>
      <escurel-trigger-dialog
        .open=${this.triggerOpen}
        .transport=${this.transport}
        .skill=${this.triggerSkill}
        .pageId=${this.triggerPageId}
        .mode=${this.triggerMode}
        .skills=${this.skills}
        .runtimes=${this.runtimes}
        @escurel-close=${()=>{this.triggerOpen=!1}}
        @escurel-triggered=${e=>{this.statusMessage=`Queued manual run event ${e.detail.eventId}.`,this.dispatchEvent(new CustomEvent("escurel-run-triggered",{bubbles:!0,composed:!0,detail:{source:"explorer-dialog",eventId:e.detail.eventId,runId:e.detail.runId}}))}}
      ></escurel-trigger-dialog>
    `}};p([k({attribute:!1})],I.prototype,"hostCapabilities",2),p([k({attribute:!1})],I.prototype,"transport",2),p([k({type:String})],I.prototype,"initialPageId",2),p([k({type:String})],I.prototype,"initialSkillId",2),p([k({type:String})],I.prototype,"initialDraftId",2),p([f()],I.prototype,"skills",2),p([f()],I.prototype,"instancesBySkill",2),p([f()],I.prototype,"expandedSkills",2),p([f()],I.prototype,"loadedSkills",2),p([f()],I.prototype,"loadingSkills",2),p([f()],I.prototype,"drafts",2),p([f()],I.prototype,"canListDrafts",2),p([f()],I.prototype,"canDeletePage",2),p([f()],I.prototype,"confirmDeletePageId",2),p([f()],I.prototype,"deleting",2),p([f()],I.prototype,"searchQuery",2),p([f()],I.prototype,"searchHits",2),p([f()],I.prototype,"searching",2),p([f()],I.prototype,"activeView",2),p([f()],I.prototype,"activePage",2),p([f()],I.prototype,"activePageModel",2),p([f()],I.prototype,"activeDraft",2),p([f()],I.prototype,"activeDraftDiff",2),p([f()],I.prototype,"neighbours",2),p([f()],I.prototype,"contextOpen",2),p([f()],I.prototype,"rawMode",2),p([f()],I.prototype,"rawContent",2),p([f()],I.prototype,"saving",2),p([f()],I.prototype,"loadingPage",2),p([f()],I.prototype,"statusMessage",2),p([f()],I.prototype,"errorMessage",2),p([f()],I.prototype,"loaded",2),p([f()],I.prototype,"runtimes",2),p([f()],I.prototype,"triggerOpen",2),p([f()],I.prototype,"triggerSkill",2),p([f()],I.prototype,"triggerPageId",2),p([f()],I.prototype,"triggerMode",2),p([f()],I.prototype,"deciding",2),p([f()],I.prototype,"decidingAction",2),p([f()],I.prototype,"confirmDiscard",2),p([f()],I.prototype,"diffError",2),p([f()],I.prototype,"draftTab",2),p([f()],I.prototype,"failedSkills",2),p([f()],I.prototype,"draftsFailed",2);function Ar(n){let r=/^---\r?\n([\s\S]*?)\r?\n---/.exec(n.content??"")?.[1];return(/^(?:title|name):[ \t]*(.+)$/m.exec(r??"")?.[1]??/^#[ \t]+(.+)$/m.exec(n.content??"")?.[1])?.trim().replace(/^(["'])(.*)\1$/,"$2")||O(n.target_page_id)}function fa(n){return{id:n||"page",description:"",required_frontmatter:[],optional_frontmatter:[],is_event_typed:!1,visibility:"public",owner_field:null,backend:{kind:"git"},capabilities:{writable:!0,granularity:"page",search:"hybrid",supports_crdt:!1},layer:"overlay",autonomy:"review"}}customElements.get("escurel-knowledge-explorer")||customElements.define("escurel-knowledge-explorer",I);var Si=[{kind:"tool_call",glyph:"\u2192",word:"Tool call",plural:"Tool calls"},{kind:"tool_result",glyph:"\u2190",word:"Result",plural:"Results"},{kind:"message",glyph:"\xB6",word:"Message",plural:"Messages"},{kind:"error",glyph:"!",word:"Error",plural:"Errors"},{kind:"command",glyph:"$",word:"Command",plural:"Commands"}],Ti=new Map(Si.map(n=>[n.kind,n])),Ke=class extends E{constructor(){super(...arguments);this.hiddenKinds=new Set}static{this.styles=[B,A`
      :host {
        display: block;
      }
      .toolbar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        margin: 0 0 8px;
      }
      .kinds {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
      }
      button {
        font: inherit;
        color: var(--vscode-button-secondaryForeground);
        background: var(--vscode-button-secondaryBackground);
        border: 1px solid var(--vscode-button-border, var(--vscode-contrastBorder, transparent));
        padding: 2px 8px;
        cursor: pointer;
      }
      button:hover:not([aria-disabled='true']) {
        background: var(--vscode-button-secondaryHoverBackground);
      }
      button:focus-visible,
      .records:focus-visible {
        outline: 2px solid var(--vscode-focusBorder);
        outline-offset: 2px;
      }
      button[aria-pressed='false'] {
        background: transparent;
        color: var(--escurel-muted);
        text-decoration: line-through;
      }
      button[aria-disabled='true'] {
        opacity: 0.55;
        cursor: not-allowed;
      }
      .stepper {
        display: flex;
        align-items: center;
        gap: 6px;
        margin-left: auto;
      }
      .step-status {
        color: var(--escurel-muted);
      }
      .records {
        list-style: none;
        margin: 0;
        padding: 0;
      }
      .record {
        display: grid;
        grid-template-columns: 6.5em 7em 1fr auto;
        gap: 2px 10px;
        align-items: baseline;
        padding: 5px 4px;
        border-bottom: 1px solid var(--escurel-border);
      }
      .record[aria-current='step'] {
        background: var(--vscode-list-inactiveSelectionBackground);
        outline: 1px solid var(--vscode-focusBorder);
      }
      .kind {
        font-weight: 600;
        white-space: nowrap;
      }
      .glyph {
        display: inline-block;
        width: 1.1em;
        margin-right: 4px;
        text-align: center;
      }
      .record.error .kind,
      .record.error .summary {
        color: var(--vscode-errorForeground);
      }
      .name {
        font-family: var(--vscode-editor-font-family, monospace);
        overflow-wrap: anywhere;
      }
      .summary {
        grid-column: 3;
        overflow-wrap: anywhere;
      }
      .when {
        grid-column: 4;
        grid-row: 1;
        white-space: nowrap;
        color: var(--escurel-muted);
        font-size: 0.9em;
      }
      .offset {
        grid-column: 1;
        grid-row: 1;
        color: var(--escurel-muted);
        font-variant-numeric: tabular-nums;
      }
      .record .kind {
        grid-column: 2;
        grid-row: 1;
      }
      .record .name {
        grid-column: 3;
        grid-row: 1;
      }
      .record .summary {
        grid-row: 2;
      }
      .note,
      .transcript-empty {
        color: var(--escurel-muted);
      }
      .transcript-empty.failed {
        color: var(--vscode-errorForeground);
      }
    `]}willUpdate(e){e.has("state")&&this.state?.status!=="ready"&&(this.cursor=void 0)}shown(e){return e.filter(t=>!this.hiddenKinds.has(t.kind))}toggle(e){let t=new Set(this.hiddenKinds);t.has(e)?t.delete(e):t.add(e),this.hiddenKinds=t,this.cursor=void 0}step(e,t){t!==0&&(this.cursor=Math.min(Math.max(0,e),t-1))}async begin(e){this.step(0,e),await this.updateComplete,this.renderRoot.querySelector(".step-next")?.focus()}onKey(e,t){if(this.cursor===void 0)return;let s={ArrowRight:this.cursor+1,ArrowDown:this.cursor+1,ArrowLeft:this.cursor-1,ArrowUp:this.cursor-1,Home:0,End:t-1}[e.key];s!==void 0&&(e.preventDefault(),this.step(s,t))}render(){let e=this.state;if(!e||e.status==="loading")return o`<p class="note" role="status">Loading the transcript…</p>`;if(e.status!=="ready")return o`<p
        class="transcript-empty ${e.status==="error"?"failed":""}"
        role=${e.status==="error"?"alert":"status"}
      >
        ${e.message}
      </p>`;if(e.records.length===0)return o`<p class="transcript-empty" role="status">The transcript is empty.</p>`;let t=this.shown(e.records),i=this.cursor!==void 0,s=i?t.slice(0,this.cursor+1):t,a=i?t[this.cursor]:void 0,d=new Set(e.records.map(l=>l.attempt)).size;return o`
      <div class="toolbar">
        <div class="kinds" role="group" aria-label="Show kinds">
          ${Si.map(({kind:l,plural:u})=>{let h=e.records.filter(g=>g.kind===l).length;return h?o`<button
                  class="kind-filter"
                  aria-pressed=${this.hiddenKinds.has(l)?"false":"true"}
                  @click=${()=>this.toggle(l)}
                >
                  ${u} (${h})
                </button>`:c})}
        </div>
        <div class="stepper" role="group" aria-label="Replay">
          ${i?o`
                  <button
                    aria-disabled=${this.cursor===0?"true":c}
                    @click=${()=>this.step(this.cursor-1,t.length)}
                  >
                    Previous
                  </button>
                  <button
                    class="step-next"
                    aria-disabled=${this.cursor===t.length-1?"true":c}
                    @click=${()=>this.step(this.cursor+1,t.length)}
                  >
                    Next
                  </button>
                  <button @click=${()=>this.cursor=void 0}>Show all</button>
                  <span class="step-status" role="status" aria-live="polite"
                    >Step ${this.cursor+1} of ${t.length}:
                    ${Ti.get(a.kind).word}</span
                  >
                `:o`<button
                  aria-disabled=${t.length===0?"true":c}
                  @click=${()=>void this.begin(t.length)}
                >
                  Step through
                </button>`}
        </div>
      </div>
      ${t.length===0?o`<p class="transcript-empty">Every kind is hidden. Turn one back on above.</p>`:o`<ol
              class="records"
              aria-label="Transcript"
              tabindex=${i?"0":c}
              @keydown=${l=>this.onKey(l,t.length)}
            >
              ${s.map(l=>{let u=Ti.get(l.kind);return o`<li
                  class="record ${l.kind==="error"?"error":""}"
                  data-kind=${l.kind}
                  aria-current=${a&&a.i===l.i?"step":c}
                >
                  <span class="offset"
                    >${l.offsetMs!==void 0?`+${Ir(l.offsetMs,{tenths:!0})}`:""}</span
                  >
                  <span class="kind"
                    ><span class="glyph" aria-hidden="true">${u.glyph}</span>${u.word}</span
                  >
                  ${l.name?o`<span class="name" title=${l.digest??""}>${l.name}</span>`:c}
                  ${d>1||l.attempt>1?o`<span class="when">attempt ${l.attempt}</span>`:c}
                  <span class="summary">${l.summary}</span>
                </li>`})}
            </ol>`}
    `}};p([k({attribute:!1})],Ke.prototype,"state",2),p([f()],Ke.prototype,"hiddenKinds",2),p([f()],Ke.prototype,"cursor",2);customElements.define("escurel-run-transcript",Ke);function Ri(n){if(n<1024)return`${n} B`;let r=e=>String(Math.round(e*10)/10);return n<1024*1024?`${r(n/1024)} KB`:`${r(n/(1024*1024))} MB`}function Ii(n){if(n<1)return"< 1 ms";if(n<1e3)return`${Math.round(n)} ms`;let r=n/1e3;if(r<60)return`${Math.round(r*10)/10} s`;let e=Math.round(r);return`${Math.floor(e/60)} min ${e%60} s`}var ma={list_inbox:"Read the inbox",list_events:"Read events",list_instances:"Looked up records",list_skills:"Read the skills",query_instance:"Queried records",expand:"Opened a page",read_page:"Read a page",search:"Searched",resolve:"Followed a link",neighbours:"Looked at related pages",create_draft:"Proposed a change",update_page:"Changed a page",capture_event:"Filed an event",assign_event:"Handed an event on",apply_op:"Edited a page",close_session:"Saved its edits",report_progress:"Reported progress"};function va(n){let r=ma[n];if(r)return r;let e=n.replace(/[_-]+/g," ").trim();return e?e.charAt(0).toUpperCase()+e.slice(1):"Tool call"}var ba="The gateway records the size and timing of each call, not its arguments or its result.",xa="Open a step to see what it asked and what came back. Both are shortened, and credentials are removed.";function Pi(n){return n.some(r=>r.argsSummary||r.resultSummary)?xa:ba}function ht(n){if(!n)return"";try{return JSON.stringify(JSON.parse(n),null,2)}catch{return n}}function Ei(n){if(n<=0)return"0";if(n<1e3)return`${Math.round(n)} ms`;if(n<6e4)return`${Math.round(n/100)/10} s`;let r=Math.round(n/1e3),e=Math.floor(r/60),t=r%60;return t===0?`${e} min`:`${e} min ${t} s`}var ya=1e4,ka=1,wa=90,Ci=[1,2,5,10,20,50,100,200,500,1e3,2e3,5e3,1e4,15e3,3e4,6e4,12e4,3e5,6e5,18e5,36e5],$a=1e4,_a=5;function Mr(n){let r=n.map(e=>J(e.at)?.getTime());if(!(n.length===0||r.some(e=>e===void 0)))return r}function Fr(n){return n.length>1&&n.every(r=>r===n[0])}function Ai(n,r,e){let t=Math.min(...n),i=J(e)?.getTime();if(i===void 0||i>=t)return t;let s=Math.max(...r.map((d,l)=>n[l]+d.durationMs));return t-i>Math.max($a,(s-t)*_a)?t:i}function Mi(n,r){let e=Mr(n);if(!e||Fr(e))return;let t=Ai(e,n,r),i=Math.max(...n.map((s,a)=>e[a]+s.durationMs));return{zero:t,totalMs:Math.max(i-t,1)}}function Fi(n){let r=Mr(n);return r&&Fr(r)?`All ${n.length} steps ran within the same second.`:void 0}function Li(n,r){let e=Mi(n,r);if(!e)return;let t=Ci.find(s=>e.totalMs/s<=5)??Ci.at(-1),i=[];for(let s=0;s<=e.totalMs;s+=t){let a=s/e.totalMs*100;a<=wa&&i.push({percent:a,label:Ei(s)})}return{totalMs:e.totalMs,ticks:i,endLabel:Ei(e.totalMs)}}function Bi(n,r){let e=Mr(n),t=J(r)?.getTime(),i=t!==void 0&&e&&!Fr(e)?Ai(e,n,r):t,s=n.reduce((l,u)=>Math.max(l,u.durationMs),0),a=Mi(n,r),d=l=>a&&a.totalMs<ya&&l>=1&&l%1e3!==0?`${Math.round(l)} ms`:Ii(l);return n.map((l,u)=>{let h=J(l.at)?.getTime(),g=l.status==="error"||l.status==="rejected",v=s>0?Math.round(l.durationMs/s*100):0,m=0,b=v;return a&&h!==void 0&&(b=Math.min(100,Math.max(l.durationMs/a.totalMs*100,ka)),m=Math.min((h-a.zero)/a.totalMs*100,100-b)),{seq:l.seq,ordinal:u+1,tool:l.tool,label:va(l.tool),outcome:l.status==="error"?"failed":l.status,failed:g,detail:l.errorCode??"",offset:i!==void 0&&h!==void 0?`+${d(Math.max(0,h-i))}`.replace("+< 1 ms","+0 ms"):"",duration:Ii(l.durationMs),barPercent:v,leftPercent:m,widthPercent:b,sizes:`sent ${Ri(l.bytes.request)} \xB7 received ${Ri(l.bytes.response)}`,args:ht(l.argsSummary),result:ht(l.resultSummary)}})}var Di={ATTRIBUTE:1,CHILD:2,PROPERTY:3,BOOLEAN_ATTRIBUTE:4,EVENT:5,ELEMENT:6},zi=n=>(...r)=>({_$litDirective$:n,values:r}),Qt=class{constructor(r){}get _$AU(){return this._$AM._$AU}_$AT(r,e,t){this._$Ct=r,this._$AM=e,this._$Ci=t}_$AS(r,e){return this.update(r,e)}update(r,e){return this.render(...e)}};var Lr=class extends Qt{constructor(e){super(e);this.prev=new Map;if(e.type!==Di.ELEMENT)throw new Error("cspStyle() can only be used in element position (<div ${cspStyle(...)}>).")}render(e){return le}update(e,[t]){let s=e.element.style,a=new Map;for(let[d,l]of Object.entries(t))l==null||l===""||a.set(d,String(l));for(let d of this.prev.keys())a.has(d)||s.removeProperty(d);for(let[d,l]of a)this.prev.get(d)!==l&&s.setProperty(d,l);return this.prev=a,le}},oe=zi(Lr);var Ta=n=>n.slice(-6);function Oi(n){let r=n.targetPageId?O(n.targetPageId):"";return{title:n.skill&&r?`${n.skill} on ${r}`:n.skill||`Run ${Ta(n.runId)}`,id:n.runId}}var Sa=new Set(["processed","failed","dead_letter","cancelled"]);function Ni(n,r){return n==="in_progress"&&Sa.has(r)?"unfinished":n}var Yt=n=>Math.round(n).toLocaleString("en-US");function Hi(n){let r=(e,t)=>`${e.toFixed(1).replace(/\.0$/,"")}${t}`;return n<1e3?String(Math.round(n)):n<1e6?r(n/1e3,"k"):r(n/1e6,"M")}function Ra(n){return n===0?"$0":n>=1?`$${n.toFixed(2)}`:`$${Number(n.toPrecision(2))}`}var Ia="cost unavailable";function qi(n){let r=n.costUsd!==void 0?Ra(n.costUsd):Ia,e=n.model?`model ${n.model}`:void 0,t=`${Yt(n.inputTokens)} input tokens`,i=`${Yt(n.outputTokens)} output tokens`;return{text:[`${Hi(n.inputTokens)} in`,`${Hi(n.outputTokens)} out`,r].filter(Boolean).join(" \xB7 "),label:`Cost: ${[t,i,r,e].filter(Boolean).join(", ")}`,title:[`Input ${Yt(n.inputTokens)} tokens`,`output ${Yt(n.outputTokens)} tokens`,r,e].filter(Boolean).join(" \xB7 ")}}var Ea={completed:"\u2713",in_progress:"\u25D0",pending:"\u25CB",blocked:"!",unfinished:"\u25CC"},Ca=n=>{switch(ki(n)){case"check":return Se();case"sync":return We();case"cross":return jt();default:return Ve()}};function Pa(n){return n.disposition==="unconfirmed"?"Unconfirmed tool outcome":n.currentUnavailable?"Recorded outcome; current page or draft unavailable":n.branch?"Current base page unavailable":"Recorded outcome; the page was not named"}var ne=class extends E{constructor(){super(...arguments);this.tab="details";this.steerText="";this.steerPending=!1;this.transcriptAsked=!1;this.loadingMore=!1;this.controlPending=!1}static{this.styles=[B,Te,se,A`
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
    `]}willUpdate(e){e.has("view")&&(this.loadingMore=!1,this.confirming=void 0,this.releaseControls(),this.transcriptAsked&&this.transcript?.status==="pending"&&this.view&&this.view.status!=="running"&&this.send({type:"load-transcript"})),e.has("steerReply")&&this.steerReply&&(this.steerPending=!1,this.steerReply.sent&&(this.steerText=""))}openTab(e,t=!1){this.tab=e,e==="transcript"&&!this.transcriptAsked&&(this.transcriptAsked=!0,this.transcript={status:"loading"},this.send({type:"load-transcript"})),t&&this.updateComplete.then(()=>this.renderRoot.querySelector(`#tab-${e}`)?.focus())}onTabKey(e){let t=e.key==="ArrowRight"||e.key==="ArrowLeft"?this.tab==="details"?"transcript":"details":e.key==="Home"?"details":e.key==="End"?"transcript":void 0;t&&(e.preventDefault(),this.openTab(t,!0))}sendSteer(){if(this.steerPending)return;let e=dt(this.steerText);this.steerProblem=e,!e&&(this.steerPending=!0,this.steerReply=void 0,this.send({type:"steer",text:this.steerText}))}heldBySection(e){let t=e.heldBy;if(!t)return c;let i=Rr(t.until);return o`<div data-testid="run-held-by">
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
        @input=${s=>{this.steerText=s.target.value,this.steerProblem&&(this.steerProblem=dt(this.steerText))}}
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
          >${i.toLocaleString("en-US")} / ${br.toLocaleString("en-US")}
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
              #${t.n}${t.requestedBy?o` · from ${t.requestedBy}`:c}${t.at?o` · ${Z(t.at)}`:c}
            </div>
            <pre class="injection-text">${t.text}</pre>
          </div>`)}
    </section>`:c}disconnectedCallback(){clearTimeout(this.pendingTimer),super.disconnectedCallback()}releaseControls(){clearTimeout(this.pendingTimer),this.controlPending=!1}axis(e){let t=Li(e.calls,e.startedAt);if(!t){let i=Fi(e.calls);return i?o`<p class="trace-same-time">${i}</p>`:c}return o`<div class="trace-axis" aria-hidden="true">
      ${t.ticks.map((i,s)=>o`<span class="tick ${s===0?"first":""}" ${oe({left:`${i.percent}%`})}
            >${i.label}</span
          >`)}
      <span class="axis-end">${t.endLabel}</span>
    </div>`}onControl(e,t){if(!(!t.enabled||this.controlPending)){if(Re(t.action)&&this.confirming!==t.action){this.confirming=t.action;return}this.confirming=void 0,this.controlPending=!0,clearTimeout(this.pendingTimer),this.pendingTimer=setTimeout(()=>this.releaseControls(),5e3),t.action==="fix-skill"&&e.skill?this.send({type:"view-skill",skill:e.skill}):this.send({type:"run-control",action:t.action,runId:e.runId})}}loadMore(e){this.loadingMore||(this.loadingMore=!0,this.requestUpdate(),this.send({type:"load-more-calls",after:e}))}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}controlHint(e){let t=(e.controls??[]).find(i=>!i.enabled&&i.disabledReason)?.disabledReason;return t?o`<p class="control-hint" id="control-hint">${t}</p>`:c}render(){if(this.error)return o`
        <div class="status-message error" role="alert">
          ${this.error.message}
          ${this.error.canReconnect?o`<button class="reconnect" @click=${()=>this.send({type:"refresh"})}>
                  Reconnect
                </button>`:o`<span>Close this panel and open the run again.</span>`}
        </div>
      `;let e=this.view;return e?o`
      <header>
        <h1>${Oi(e).title}</h1>
        <span class="chip status-chip ${e.tone}"
          >${Ca(e.status)}${xe(e.status)}</span
        >
        ${e.usage?(()=>{let t=qi(e.usage);return o`<span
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
        ${this.confirming&&Re(this.confirming)?ce(Re(this.confirming),()=>{let t=(e.controls??[]).find(i=>i.action===this.confirming);t&&this.onControl(e,t)},()=>this.confirming=void 0):c}
      </header>
      ${e.failure?o`<div class="failure-banner" role="alert">
              <strong>${e.status==="dead_letter"?"Gave up:":"Failed:"}</strong>
              ${e.failure}
            </div>`:c}
      <div class="meta">
        <span>${bi(e)}</span>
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
                ${O(e.targetPageId)}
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
              <escurel-run-transcript .state=${this.transcript}></escurel-run-transcript>
            </div>`:this.detailsPanel(e)}
    `:o`<div class="status-message" role="status">Loading run…</div>`}outputsSection(e){let t=new Set,i=[...e.calls].reverse().filter(u=>{let h=u.output;return h?!h.draftId||h.disposition==="unconfirmed"?!0:t.has(h.draftId)?!1:(t.add(h.draftId),!0):!1}).reverse(),s=i.filter(u=>u.output?.disposition==="committed").length,a=i.filter(u=>u.output?.disposition==="proposed"&&!u.output.currentUnavailable).length,d=i.filter(u=>u.output?.disposition==="discarded").length,l=i.filter(u=>u.output?.disposition==="unconfirmed").length;return e.status.trim().toLowerCase()==="planned"&&i.length===0?c:o`<section class="outputs" aria-label="Outputs">
      <h2>Outputs</h2>
      <p>
        ${i.length?o`Recorded: ${s} committed ${s===1?"change":"changes"};
              ${a} ${a===1?"draft":"drafts"} awaiting review; ${d}
              discarded; ${l} unconfirmed`:"No recorded outputs \u2014 outcome unknown"}
      </p>
      ${i.map(u=>o`<div>
            ${u.output.disposition} ·
            ${u.output.draftId||(u.output.branch?u.output.basePageId:u.output.pageId)?o`<button
                    class="link output-link"
                    @click=${()=>this.send({type:"open-output",seq:u.seq})}
                  >
                    ${u.output.draftId?"Review":u.output.branch?"Open current base page":"Open current page"}
                    ${O((u.output.branch?u.output.basePageId:u.output.pageId)??u.output.draftId)}
                  </button>`:Pa(u.output)}
            ${u.output.branch?o`<span>Overlay: ${u.output.pageId} (${u.output.branch})</span>`:c}
            ${u.output.version?o`<span> @ ${u.output.version}</span>`:c}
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
              <div class="md summary-card">${Q(e.summary)}</div>
            </section>`:c}
      <section aria-label="Plan">
        <h2>Plan</h2>
        ${e.plan.length?o`<div class="plan-list">
                ${e.plan.map(t=>{let i=Ni(t.status,e.status);return o`
                    <div class="plan-step ${i}">
                      <span class="glyph" aria-hidden="true">${Ea[i]}</span
                      ><span class="step-text">${t.step}</span
                      ><span class="step-status"
                        >${i==="unfinished"?"not finished":i.replace("_"," ")}</span
                      >
                    </div>
                  `})}
              </div>`:o`<p class="muted">${yi(e.status)}</p>`}
        ${e.planNote?o`<div class="md plan-note">${Q(e.planNote)}</div>`:c}
      </section>
      <section aria-label="What the agent did">
        <h2>What the agent did</h2>
        ${e.calls.length?o`<p class="timeline-note">
                Each bar shows when a step ran and how long it took. ${Pi(e.calls)}
              </p>`:c}
        ${this.axis(e)}
        ${e.calls.length?Bi(e.calls,e.startedAt).map(t=>o`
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
                        ><span ${oe({left:`${t.leftPercent}%`,width:`${t.widthPercent}%`})}></span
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
                        >${Z(t.startedAt)||"\u2014"} →
                        ${Z(t.endedAt)||"\u2014"}</span
                      ><span>· ${Vt(t.startedAt,t.endedAt)||"\u2014"}</span
                      ><span>· ${t.outcome}</span>
                    </div>
                    ${t.error?o`<div class="attempt-error">${t.error}</div>`:c}
                  </div>
                `):o`<p class="muted">${xi(e.status)}</p>`}
      </section>
    </div>`}};p([k({attribute:!1})],ne.prototype,"view",2),p([k({attribute:!1})],ne.prototype,"error",2),p([k({attribute:!1})],ne.prototype,"transcript",2),p([k({attribute:!1})],ne.prototype,"steerReply",2),p([f()],ne.prototype,"tab",2),p([f()],ne.prototype,"steerText",2),p([f()],ne.prototype,"steerProblem",2),p([f()],ne.prototype,"steerPending",2),p([f()],ne.prototype,"controlPending",2),p([f()],ne.prototype,"confirming",2);customElements.define("escurel-run-detail",ne);var Aa={event:G`<path d="M9 1.5 3.5 9H8l-1 5.5L12.5 7H8z" />`,cascade:G`<path d="M3 2.5v4.5a2.5 2.5 0 0 0 2.5 2.5H12" /><path d="m9.5 7 2.5 2.5-2.5 2.5" />`,run:G`<circle cx="8" cy="8" r="6" /><path d="M6.8 5.6v4.8L10.6 8z" />`,changeset:G`<circle cx="4.5" cy="3.5" r="1.5" /><circle cx="4.5" cy="12.5" r="1.5" /><circle cx="11.5" cy="12.5" r="1.5" /><path d="M4.5 5v6M11.5 11V6.5A2 2 0 0 0 9.5 4.5H7.5" />`,page:G`<path d="M4 1.5h5l3 3v10H4z" /><path d="M9 1.5v3h3M6 8h4M6 10.5h4" />`};function Vi(n){return G`<svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">${Aa[n]}</svg>`}function Wi(){return G`<svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><circle cx="8" cy="5" r="2.6" /><path d="M2.8 14c.6-3 2.7-4.4 5.2-4.4s4.6 1.4 5.2 4.4" /></svg>`}var sh=.4,oh=2.5;function ji(n){return Math.min(2.5,Math.max(.4,n))}function Br(n,r,e){let t=ji(e);if(n.zoom===0)return{x:n.x,y:n.y,zoom:t};let i=t/n.zoom;return{x:r.x-(r.x-n.x)*i,y:r.y-(r.y-n.y)*i,zoom:t}}function Ui(n,r,e=0,t=2.5){if(n.width<=0||n.height<=0||r.width<=0||r.height<=0)return{x:0,y:0,zoom:1};let i=Math.max(1,r.width-e*2),s=Math.max(1,r.height-e*2),a=i/n.width,d=s/n.height,l=Math.min(t,ji(Math.min(a,d))),u=n.width*l,h=n.height*l;return{x:(r.width-u)/2,y:(r.height-h)/2,zoom:l}}function Gi(n,r,e,t=0){let i=r.x*n.zoom+n.x,s=(r.x+r.width)*n.zoom+n.x,a=r.y*n.zoom+n.y,d=(r.y+r.height)*n.zoom+n.y,l=t,u=e.width-t,h=t,g=e.height-t,v=n.x,m=n.y;return i<l?v=n.x+(l-i):s>u&&(v=n.x-(s-u)),a<h?m=n.y+(h-a):d>g&&(m=n.y-(d-g)),{x:v,y:m,zoom:n.zoom}}function Ki(n,r){let e;n.kind==="run"?e="run":n.kind==="changeset"?e="changeset":n.kind==="draft"?e="page":e=n.id===r?"event":"cascade";let t=e==="page"?n.skill:e==="run"&&n.pageId?`on ${O(n.pageId,n.skill)}`:void 0;return{type:e,label:e,icon:e,accent:e,...t?{qualifier:t}:{}}}var Ma=new Set(["promoted","discarded"]);function Qi(n,r,e){if(n==="changeset"&&r==="open")return{reason:"review",text:"Review changes"};if(n==="draft"&&r==="open"&&!e)return{reason:"review",text:"Review changes"};if(n==="run"){if(r==="planned")return{reason:"approve-plan",text:"Approve the plan"};if(r==="failed")return{reason:"failed",text:"Run failed"};if(r==="dead_letter")return{reason:"failed",text:"Run dead-lettered"};if(r==="awaiting_human")return{reason:"ask-human",text:"Waiting for your answer"}}}function Yi(n,r){return r===null?"normal":n==="event"?r==="processed"?"compact":"normal":n==="run"?r==="processed"||r==="cancelled"?"compact":"normal":Ma.has(r)?"compact":"normal"}function gt(n){switch(n){case"processed":return{text:"done",icon:"check"};case"promoted":return{text:"applied",icon:"check"};case"approved":return{text:"approved",icon:"check"};case"inbox":return{text:"waiting",icon:"clock"};case"open":return{text:"open",icon:"clock"};case"planned":return{text:"plan ready",icon:"clock"};case"running":return{text:"running",icon:"sync"};case"failed":return{text:"failed",icon:"cross"};case"dead_letter":return{text:"gave up",icon:"cross"};case"cancelled":return{text:"cancelled",icon:"cross"};case"discarded":return{text:"discarded",icon:"cross"};default:return{text:n.replaceAll("_"," "),icon:"none"}}}function Xi(n){switch(n){case"processed":case"promoted":case"approved":return"ok";case"failed":case"dead_letter":case"cancelled":case"discarded":return"bad";case"inbox":case"open":case"planned":case"running":return"wait";default:return"neutral"}}var Ji=n=>n<.85;function Fa(n){let r=n.lanes.map(t=>t.y).sort((t,i)=>t-i),e=t=>{let i=0;return r.forEach((s,a)=>{t.y+t.height/2>=s&&(i=a)}),i};return n.nodes.filter(t=>!t.hidden).map(t=>({n:t,lane:e(t)})).sort((t,i)=>t.lane-i.lane||t.n.x-i.n.x||t.n.y-i.n.y).map(t=>t.n)}function Zi(n,r){let e=Fa(r);if(e.length===0)return;let t=new Map(n.nodes.map(a=>[a.id,a])),i=e.find(a=>t.get(a.id)?.needsYou);return i?i.id:(e.find(a=>a.id===n.rootEventId)??e[0])?.id}var zr=(n,r,e)=>Math.min(e,Math.max(r,n)),Dr=24;function es(n,r,e){let{width:t,height:i}=n.bounds,s=t>e.width,a=e.height>0&&i>e.height,d=r?n.nodes.find(g=>g.id===r):void 0;if(!d||!s&&!a)return{x:0,y:0,zoom:1};let l=0;if(s){let g=n.nodes.filter(y=>!y.hidden&&y.x<d.x).reduce((y,C)=>y===void 0||C.x>y?C.x:y,void 0),v=d.x-Dr,m=g!==void 0?g-Dr:void 0,b=m!==void 0&&d.x+d.width+Dr-m<=e.width;l=zr(-(b?m:v),e.width-t,0)}let u=d.y+d.height/2,h=a?zr(e.height/2-u,e.height-i,0):0;return{x:l,y:h,zoom:1}}function ts(n,r,e){let t=(i,s,a)=>{let d=i*n.zoom;if(s<=0||d<=s)return;let l=s/d;return{size:l,pos:zr(-a/d,0,1-l)}};return{h:t(r.width,e.width,n.x),v:t(r.height,e.height,n.y)}}function rs(n,r,e){if(e<=0)return 0;let t=new Set(n.nodes.filter(s=>!s.hidden).map(s=>s.x)),i=0;for(let s of t)s*r.zoom+r.x>=e&&(i+=1);return i}var Da=40,ee=class extends E{constructor(){super(...arguments);this.clock=()=>new Date;this.focusedNodeId="";this.selectedNodeId="";this.hoveredNodeId="";this.viewport={x:0,y:0,zoom:1};this.isPanning=!1;this.firstViewApplied=!1;this.areaSize={width:0,height:0};this.panStart={x:0,y:0};this.viewportStart={x:0,y:0}}static{this.styles=[B,A`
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
    `]}willUpdate(e){if(e.has("view")&&this.view?.rootEventId!==this.lastRootEventId&&(this.lastRootEventId=this.view?.rootEventId,this.firstViewApplied=!1),this.selectedNodeId&&(e.has("view")||e.has("layout"))&&!this.view?.nodes.some(t=>t.id===this.selectedNodeId)&&(this.selectedNodeId=""),e.has("focus")||e.has("layout")){let t=this.layout?.nodes.filter(s=>!s.hidden)??[];t.some(s=>s.id===this.focusedNodeId)||(this.focusedNodeId=this.focus?.first&&t.some(s=>s.id===this.focus?.first)?this.focus.first:t[0]?.id??"")}}updated(){let e=this.shadowRoot?.querySelector(".canvas-area")??void 0;if(this.observeArea(e),this.firstViewApplied||!this.layout||!this.view||!e||!e.clientWidth)return;this.firstViewApplied=!0;let t=es(this.layout,Zi(this.view,this.layout),{width:e.clientWidth,height:e.clientHeight});queueMicrotask(()=>{this.viewport=t})}observeArea(e){if(e===this.observedArea||(this.resizeObserver?.disconnect(),this.observedArea=e,!e))return;let t=()=>{let i=this.observedArea;i&&(i.clientWidth!==this.areaSize.width||i.clientHeight!==this.areaSize.height)&&(this.areaSize={width:i.clientWidth,height:i.clientHeight})};queueMicrotask(t),typeof ResizeObserver<"u"&&(this.resizeObserver=new ResizeObserver(t),this.resizeObserver.observe(e))}disconnectedCallback(){this.resizeObserver?.disconnect(),this.resizeObserver=void 0,this.observedArea=void 0,super.disconnectedCallback()}selectNode(e){this.selectedNodeId=e,this.focusedNodeId=e,this.panToFocusedNode()}focusNode(e){this.focusedNodeId=e,this.panToFocusedNode(),this.updateComplete.then(()=>{this.shadowRoot?.querySelector(`.card[data-node-id="${e}"]`)?.focus()})}panToFocusedNode(){let e=this.layout?.nodes.find(i=>i.id===this.focusedNodeId),t=this.shadowRoot?.querySelector(".canvas-area");if(e&&t){let i={width:t.clientWidth||800,height:t.clientHeight||600};this.viewport=Gi(this.viewport,e,i,20)}}renderChip(e){let t=gt(e.text),i=t.icon==="check"?Se():t.icon==="cross"?jt():t.icon==="sync"?We():t.icon==="clock"?Ut():c;return o`<span class="chip ${e.tone} state-${Xi(e.text)}" title=${e.text}
      >${i}${t.text}</span
    >`}fit(){if(!this.layout)return;let e=this.shadowRoot?.querySelector(".canvas-area"),t={width:e?.clientWidth||800,height:e?.clientHeight||600},i=Ui(this.layout.bounds,t,20,1);this.viewport={...i,y:Math.min(i.y,Da)}}zoomBy(e){let t=this.shadowRoot?.querySelector(".canvas-area"),i={x:(t?.clientWidth||800)/2,y:(t?.clientHeight||600)/2};this.viewport=Br(this.viewport,i,this.viewport.zoom*e)}send(e){this.dispatchEvent(new CustomEvent("escurel-message",{detail:e,bubbles:!0,composed:!0}))}handlePointerDown(e){let t=e.target;t.closest(".card")||t.closest(".toolbar")||t.closest("button")||(this.isPanning=!0,this.panStart={x:e.clientX,y:e.clientY},this.viewportStart={x:this.viewport.x,y:this.viewport.y},e.currentTarget.setPointerCapture(e.pointerId))}handlePointerMove(e){if(!this.isPanning)return;let t=e.clientX-this.panStart.x,i=e.clientY-this.panStart.y;this.viewport={...this.viewport,x:this.viewportStart.x+t,y:this.viewportStart.y+i}}handlePointerUp(e){if(this.isPanning){this.isPanning=!1;try{e.currentTarget.releasePointerCapture(e.pointerId)}catch{}}}handleWheel(e){e.preventDefault();let t=e.currentTarget.getBoundingClientRect(),i={x:e.clientX-t.left,y:e.clientY-t.top},s=e.deltaY<0?1.1:.9;this.viewport=Br(this.viewport,i,this.viewport.zoom*s)}handleCardKeydown(e,t){if(e.target===e.currentTarget)switch(e.key){case"ArrowRight":{let i=this.focus?.steps[t]?.next;i&&(e.preventDefault(),this.focusNode(i));break}case"ArrowLeft":{let i=this.focus?.steps[t]?.back;i&&(e.preventDefault(),this.focusNode(i));break}case"ArrowUp":{let i=this.focus?.steps[t]?.up;i&&(e.preventDefault(),this.focusNode(i));break}case"ArrowDown":{let i=this.focus?.steps[t]?.down;i&&(e.preventDefault(),this.focusNode(i));break}case"Enter":{e.preventDefault(),this.send({type:"open-node",nodeId:t});break}case" ":{e.preventDefault(),this.selectNode(t),this.send({type:"select-node",nodeId:t});break}case"Escape":{e.preventDefault(),this.shadowRoot?.querySelector(".toolbar button")?.focus();break}case"+":case"=":{e.preventDefault(),this.zoomBy(1.25);break}case"-":case"_":{e.preventDefault(),this.zoomBy(.8);break}case"0":{e.preventDefault(),this.fit();break}}}treeLevel(e){let t=new Map(this.view?.nodes.map(a=>[a.id,a.parent])),i=1,s=new Set;for(let a=t.get(e);a&&!s.has(a);a=t.get(a))s.add(a),i+=1;return i}renderChangesetDetails(e){let t=e.changeset;if(!t||e.emphasis!=="needs-you")return c;let i=Wt(t.at,this.clock()),s=[t.author,i].filter(Boolean).join(" \xB7 "),a=t.drafts.slice(0,4),d=t.drafts.length-a.length;return o`
      ${s?o`<div class="changeset-author" title="${t.at??""}">${s}</div>`:c}
      <div class="draft-list">
        ${a.map(l=>o`<button
              class="draft-entry"
              title="Open ${l.title}"
              @click=${u=>{u.stopPropagation(),this.send({type:"open-node",nodeId:l.id})}}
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
    `}renderScrollbars(){if(!this.layout)return c;let e=ts(this.viewport,this.layout.bounds,this.areaSize),t=(s,a)=>{let d=s==="h"?{left:`${a.pos*100}%`,width:`${a.size*100}%`}:{top:`${a.pos*100}%`,height:`${a.size*100}%`};return o`<div
        class="scroll-track ${s}"
        aria-hidden="true"
        @pointerdown=${l=>l.stopPropagation()}
      >
        <div
          class="scroll-thumb ${s}"
          ${oe(d)}
          @pointerdown=${l=>this.startThumbDrag(l,s)}
          @pointermove=${l=>this.moveThumbDrag(l)}
          @pointerup=${()=>this.thumbDrag=void 0}
          @pointercancel=${()=>this.thumbDrag=void 0}
        ></div>
      </div>`},i=rs(this.layout,this.viewport,this.areaSize.width);return o`${e.h?t("h",e.h):c}${e.v?t("v",e.v):c}${i>0?o`<div class="edge-fade" aria-hidden="true"></div>
            <button
              class="edge-more"
              title="Show the rest of the thread"
              @pointerdown=${s=>s.stopPropagation()}
              @click=${()=>this.panRight()}
            >
              ${i} more ${i===1?"stage":"stages"} →
            </button>`:c}`}panRight(){if(!this.layout)return;let e=this.areaSize.width||800,t=e-this.layout.bounds.width*this.viewport.zoom;this.viewport={...this.viewport,x:Math.max(t,this.viewport.x-Math.round(e*.8))}}startThumbDrag(e,t){e.stopPropagation(),this.thumbDrag={axis:t,start:t==="h"?e.clientX:e.clientY,origin:t==="h"?this.viewport.x:this.viewport.y},e.currentTarget.setPointerCapture(e.pointerId)}moveThumbDrag(e){let t=this.thumbDrag;if(!t||!this.layout)return;let i=t.axis==="h"?this.areaSize.width:this.areaSize.height,s=(t.axis==="h"?this.layout.bounds.width:this.layout.bounds.height)*this.viewport.zoom;if(i<=0)return;let a=((t.axis==="h"?e.clientX:e.clientY)-t.start)*(s/i),d=Math.min(0,i-s),l=Math.max(d,Math.min(0,t.origin-a));this.viewport=t.axis==="h"?{...this.viewport,x:l}:{...this.viewport,y:l}}renderCard(e,t,i){let s=e.id===this.focusedNodeId,a=e.id===this.selectedNodeId,d=Ki(e,this.view?.rootEventId??""),l=e.emphasis==="compact",u=e.needsYou,h=[`${d.label}: ${e.title}${d.qualifier?` (${d.qualifier})`:""}`,e.subtitle,e.state,u?`needs you: ${u.text}`:void 0].filter(Boolean).join(", "),g=l||i?[`${d.label}: ${e.title}${d.qualifier?` (${d.qualifier})`:""}`,e.subtitle,e.state,u?.text,...e.meta].filter(Boolean).join(`
`):c,v=e.subtitle&&e.subtitle!==d.label?e.subtitle:void 0,m=e.children.some(b=>this.layout?.nodes.find(C=>C.id===b)?.hidden===!0);return o`
      <div
        class="card type-${d.type} ${l?"compact":""} ${u?"needs-you":""} ${a?"selected":""}"
        data-node-id="${e.id}"
        role="treeitem"
        aria-level="${this.treeLevel(e.id)}"
        aria-selected="${a?"true":"false"}"
        aria-label="${h}"
        title=${g}
        aria-expanded="${e.collapsible?m?"false":"true":c}"
        tabindex="${s?"0":"-1"}"
        ${oe({left:`${t.x}px`,top:`${t.y}px`,width:`${t.width}px`,height:`${t.height}px`})}
        @click=${()=>{this.selectNode(e.id),this.send({type:"select-node",nodeId:e.id})}}
        @dblclick=${()=>this.send({type:"open-node",nodeId:e.id})}
        @pointerenter=${()=>this.hoveredNodeId=e.id}
        @pointerleave=${()=>{this.hoveredNodeId===e.id&&(this.hoveredNodeId="")}}
        @keydown=${b=>this.handleCardKeydown(b,e.id)}
      >
        <div class="card-header">
          <span class="type-icon">${Vi(d.type)}</span>
          <span class="card-title" title="${e.title}">${e.title}</span>
          ${e.collapsible?o`<button
                  class="collapse-toggle"
                  aria-label="Toggle collapse ${e.title}"
                  @click=${b=>{b.stopPropagation(),this.send({type:"toggle-collapse",nodeId:e.id})}}
                >
                  ${m?"\u25B6":"\u25BC"}
                </button>`:c}
        </div>
        ${l?o`<div class="compact-line">
                <span class="type-label">${d.label}</span>
                ${d.qualifier?o`<span class="type-qualifier" title=${d.qualifier}
                        >${d.qualifier}</span
                      >`:c}
                ${e.chips.map(b=>this.renderChip(b))}
              </div>`:o`<div class="type-line">
                  <span class="type-label">${d.label}</span>
                  ${d.qualifier?o`<span class="type-qualifier" title=${d.qualifier}
                          >${d.qualifier}</span
                        >`:c}
                  ${v?o`<span class="card-subtitle" title="${v}">${v}</span>`:c}
                </div>
                ${u?o`<div class="needs-row">
                        <span class="needs-badge"
                          >${Wi()}<span class="needs-text">Needs you</span></span
                        >
                        <span class="needs-reason" title="${u.text}">${u.text}</span>
                      </div>`:c}
                ${this.renderChangesetDetails(e)}
                ${e.meta.length&&!e.changeset?.drafts.length?o`<div class="meta-lines">
                        ${e.meta.slice(0,4).map(b=>o`<div class="meta-line">${b}</div>`)}
                      </div>`:c}`}
        ${l?c:o`<div class="card-footer">
                ${e.chips.map(b=>this.renderChip(b))}
                ${u?.reason==="approve-plan"?o`<div class="gate-actions">
                        <button
                          class="approve-btn"
                          @click=${b=>{b.stopPropagation(),this.send({type:"run-control",action:"approve",runId:e.id})}}
                        >
                          Approve plan
                        </button>
                      </div>`:u?.reason==="failed"?o`<div class="gate-actions">
                          <button
                            class="retry-btn"
                            @click=${b=>{b.stopPropagation(),this.send({type:"run-control",action:"retry",runId:e.id})}}
                          >
                            Retry
                          </button>
                        </div>`:c}
                ${e.gate?o`<div class="gate-actions">
                        <button
                          class="promote-btn"
                          aria-disabled=${e.gate.disabledReason?"true":c}
                          @click=${b=>{b.stopPropagation(),!e.gate?.disabledReason&&this.send({type:"promote",changesetId:e.gate?.changesetId,draftId:e.gate?.draftId})}}
                        >
                          ${e.kind==="changeset"?`Promote all ${e.gate.drafts}`:"Promote"}
                        </button>
                        <button
                          class="discard-btn"
                          aria-disabled=${e.gate.disabledReason?"true":c}
                          @click=${b=>{b.stopPropagation(),!e.gate?.disabledReason&&this.send({type:"discard",changesetId:e.gate?.changesetId,draftId:e.gate?.draftId})}}
                        >
                          Discard
                        </button>
                        ${e.kind==="changeset"?o`<button
                                class="review-btn"
                                @click=${b=>{b.stopPropagation(),this.send({type:"open-node",nodeId:e.id})}}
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
      `;if(!this.view||!this.layout||!this.focus)return o`<div class="status-message" role="status">Loading thread…</div>`;if(this.view.nodes.length===0)return o`<div class="status-message empty" role="status">No events in this thread.</div>`;let e=Ji(this.viewport.zoom),t=new Map(this.view.nodes.map(s=>[s.id,s])),i=this.layout.nodes.filter(s=>!s.hidden);return o`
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
          ${oe({"--zoom":String(this.viewport.zoom)})}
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
              ${oe({transform:`translateX(${this.viewport.x}px)`})}
            >
              ${this.layout.columnHeaders.map(s=>o`<div
                    class="column-header"
                    role="heading"
                    aria-level="2"
                    aria-label=${s.label}
                    ${oe({left:`${s.x*this.viewport.zoom}px`})}
                  >
                    ${e?s.label.split("\xB7")[0].trim():s.label}
                  </div>`)}
            </div>
          </div>

          <div
            class="transformed-viewport"
            ${oe({transform:`translate(${this.viewport.x}px, ${this.viewport.y}px) scale(${this.viewport.zoom})`})}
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
              ${this.layout.wires.map(s=>{let a=s.from===this.selectedNodeId||s.to===this.selectedNodeId||s.from===this.hoveredNodeId||s.to===this.hoveredNodeId;return G`<path
                  d="${s.path}"
                  class="wire ${s.style} ${a?"emphasised":""}"
                  marker-end="url(#${a?"wire-head-emphasised":"wire-head"})"
                />`})}
            </svg>

            ${this.layout.lanes.filter(s=>s.index>0).map(s=>o`
                  <div
                    class="lane-divider"
                    aria-hidden="true"
                    ${oe({top:`${s.y-6}px`,width:`${this.layout.bounds.width}px`})}
                  ></div>
                  <div
                    class="lane-caption"
                    aria-hidden="true"
                    ${oe({top:`${s.y-24}px`,left:`${32}px`})}
                  >
                    follow-up${s.title?o` · ${s.title}`:c}
                  </div>
                `)}
            ${i.map(s=>{let a=t.get(s.id);return a?this.renderCard(a,s,e):c})}
          </div>
          ${this.renderScrollbars()}
        </div>
      </div>
    `}};p([k({attribute:!1})],ee.prototype,"view",2),p([k({attribute:!1})],ee.prototype,"layout",2),p([k({attribute:!1})],ee.prototype,"focus",2),p([k({attribute:!1})],ee.prototype,"error",2),p([k({attribute:!1})],ee.prototype,"clock",2),p([f()],ee.prototype,"focusedNodeId",2),p([f()],ee.prototype,"selectedNodeId",2),p([f()],ee.prototype,"hoveredNodeId",2),p([f()],ee.prototype,"viewport",2),p([f()],ee.prototype,"isPanning",2),p([f()],ee.prototype,"areaSize",2);customElements.get("escurel-thread-canvas")||customElements.define("escurel-thread-canvas",ee);var Or=class extends E{constructor(){super(...arguments);this.onWikilink=e=>{e.stopPropagation(),this.emit({type:"open-wikilink",wikilink:e.detail})}}static{this.properties={state:{attribute:!1}}}static{this.styles=[B,se,A`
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
          <div class="text md">${Q(e.text)}</div>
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
    `:o`<div class="status" role="status">Loading…</div>`}};customElements.define("escurel-chat",Or);var Nr=50;function za(n){let r=/^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/.exec(n);if(!r)return{entries:[],body:n};let e=r[1]??"",t=r[2]??"",i=[];for(let s of e.split(/\r?\n/)){let a=s.trim();if(!a||a.startsWith("#"))continue;let d=a.indexOf(":");d<=0||i.push({key:a.slice(0,d).trim(),value:a.slice(d+1).trim().replace(/^["']|["']$/g,"")})}return{entries:i,body:t}}function Oa(n){let r=new Set,e=[],t=i=>{for(let s of i)if(s.t==="wikilink")r.add(`[[${s.target}]]`);else if(s.t==="link"){let a=s.c.map(d=>"v"in d?d.v:"").join("");Dt(a,s.href)&&e.push(`Link label "${a}" differs from destination host ${pt(s.href)}`)}else"c"in s&&Array.isArray(s.c)&&t(s.c)};for(let i of Ot(n))if("c"in i&&Array.isArray(i.c))if(i.t==="quote")for(let s of i.c)"c"in s&&Array.isArray(s.c)&&t(s.c);else t(i.c);else if(i.t==="ul"||i.t==="ol")for(let s of i.items)t(s);else i.t==="table"&&(i.head.forEach(t),i.rows.forEach(s=>s.forEach(t)));return{wikilinks:[...r],linkWarnings:e}}function Na(n){return Number.isFinite(n)?new Date(n).toISOString().replace(".000Z","Z"):"unknown"}function Ha(){let n=Date.now();return{since:new Date(n-30*864e5).toISOString(),until:new Date(n).toISOString()}}var z=class extends E{constructor(){super(...arguments);this.activeTab="markdown";this.markdownSource="";this.initialQueryRef="";this.loading=!1;this.resolvedLinks={};this.tools=[];this.toolProfile="all";this.agents=[];this.runtimes=[];this.credentials=[];this.endpoints=[];this.endpointProbes=[];this.bindingProbes=[];this.packs=[];this.queryRef="";this.queryParamsText="{}";this.probingEndpoints=!1;this.probingBindings=!1;this.runningQuery=!1;this.webhookConfigured=!1;this.webhookDeliveries=[];this.loadedTabs=new Set}static{this.styles=[B,se,A`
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
    `]}willUpdate(e){e.has("defaultToolProfile")&&(this.toolProfile=this.defaultToolProfile??"all"),e.has("initialQueryRef")&&this.initialQueryRef&&this.queryRef!==this.initialQueryRef&&(this.queryRef=this.initialQueryRef),e.has("transport")&&this.transport&&(this.toolProfile=this.defaultToolProfile??"all")}updated(e){e.has("transport")&&this.transport?(this.loadedTabs.clear(),queueMicrotask(()=>void this.bootstrap())):e.has("activeTab")&&this.transport&&queueMicrotask(()=>void this.loadTab(this.activeTab))}async bootstrap(){if(this.transport){this.loading=!0,this.error=void 0;try{this.caps=await Ln(this.transport),await this.loadTab(this.activeTab)}catch(e){this.error=e instanceof Error?e.message:String(e)}finally{this.loading=!1}}}async loadTab(e,t=!1){if(this.transport&&!(!t&&this.loadedTabs.has(e))){this.error=void 0;try{if(e==="tools")this.tools=this.transport.listToolDescriptors?await this.transport.listToolDescriptors():(await this.transport.listTools()).map(i=>({name:i})),this.loadedTabs.add(e);else if(e==="agents"&&this.caps?.hasAgents){if(this.agents=this.transport.listAgents?await this.transport.listAgents():[],this.caps.isAdmin&&this.transport.usageReport)try{this.agentUsage=await this.transport.usageReport({group_by:["agent"],...Ha()}),this.agentUsageNotice=void 0}catch(i){this.agentUsage=void 0,this.agentUsageNotice=i instanceof Error?i.message:"Run metrics require admin access."}else this.agentUsage=void 0,this.agentUsageNotice="30d run and cost metrics require an admin sign-in.";this.loadedTabs.add(e)}else if(e==="runtimes"&&this.caps?.hasRuntimes){let i=this.transport.listRuntimes?await this.transport.listRuntimes():{runtimes:[]};this.runtimes=i.runtimes??[],this.loadedTabs.add(e)}else if(e==="backends"&&this.caps?.hasBackends){let[i,s,a]=await Promise.all([this.transport.listCredentials?.().catch(()=>({credentials:[]})),this.transport.listEndpoints?.().catch(()=>({endpoints:[]})),this.transport.listPacks?.().catch(()=>({packs:[]}))]);this.credentials=i?.credentials??[],this.endpoints=s?.endpoints??[],this.packs=a?.packs??[],this.loadedTabs.add(e)}else if(e==="webhooks"&&this.caps?.hasWebhooks){let i=await this.transport.listWebhookDeliveries?.(100);this.webhookConfigured=!!i?.configured,this.webhookDeliveries=i?.deliveries??[],this.loadedTabs.add(e)}}catch(i){this.error=i instanceof Error?i.message:String(i)}}}selectTab(e){this.activeTab=e}async validateWikilinks(e){if(!this.transport||!e.length)return;let t={...this.resolvedLinks};await Promise.all(e.map(async i=>{try{let s=await this.transport.resolve(i);t[i]=s.exists?"valid":"missing"}catch{t[i]="unchecked"}})),this.resolvedLinks=t}async runEndpointProbe(){if(this.transport?.validateEndpoints){this.probingEndpoints=!0;try{let e=await this.transport.validateEndpoints();this.endpointProbes=e.endpoints??[]}catch(e){this.error=e instanceof Error?e.message:String(e)}finally{this.probingEndpoints=!1}}}async runBindingProbe(){if(this.transport?.validateBindings){this.probingBindings=!0;try{let e=await this.transport.validateBindings();this.bindingProbes=e.bindings??[]}catch(e){this.error=e instanceof Error?e.message:String(e)}finally{this.probingBindings=!1}}}async runQueryInstance(){if(this.transport?.queryInstance){this.runningQuery=!0,this.queryError=void 0;try{let e=this.queryParamsText.trim()?JSON.parse(this.queryParamsText):{};if(!e||typeof e!="object"||Array.isArray(e))throw new Error("Parameters must be a JSON object.");let t={};for(let[i,s]of Object.entries(e))typeof s=="string"||typeof s=="number"||typeof s=="boolean"?t[i]=s:t[i]=JSON.stringify(s);this.queryResult=await this.transport.queryInstance({ref:this.queryRef.trim(),params:t})}catch(e){this.queryError=e instanceof Error?e.message:String(e)}finally{this.runningQuery=!1}}}visibleTabs(){let e=[{id:"markdown",label:"Markdown"},{id:"tools",label:"Tools"}];return this.caps?.hasAgents&&e.push({id:"agents",label:"Agents"}),this.caps?.hasRuntimes&&e.push({id:"runtimes",label:"Runtimes"}),this.caps?.hasBackends&&e.push({id:"backends",label:"Backends & Packs"}),this.caps?.hasWebhooks&&e.push({id:"webhooks",label:"Webhooks & Shadow"}),e}renderMarkdownTab(){let{entries:e,body:t}=za(this.markdownSource),{wikilinks:i,linkWarnings:s}=Oa(t);return o`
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
            <div class="preview-box md">${Q(t)}</div>
          </div>
        </div>
      </div>
    `}renderToolsTab(){let e=mt(this.tools,"personal"),t=mt(this.tools,"knowledge"),i=mt(this.tools,this.toolProfile),s=i.filter(u=>(u.scope??"agent")!=="admin"),a=i.filter(u=>u.scope==="admin"),d=(u,h)=>o`
      <div class="card">
        <h2>
          <span>${u}</span>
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
                  ${h.map(g=>o`
                    <tr>
                      <td class="mono">${g.name}</td>
                      <td>
                        <div class="badge-row">
                          <span class="badge ${g.scope==="admin"?"admin":"accent"}"
                            >${g.scope??"agent"}</span
                          >
                          ${g.annotations?.readOnlyHint?o`<span class="badge ok">read-only</span>`:c}
                          ${g.annotations?.destructiveHint?o`<span class="badge bad">destructive</span>`:c}
                          ${g.annotations?.idempotentHint?o`<span class="badge">idempotent</span>`:c}
                          ${g._meta?.ui?.resourceUri?o`<span class="badge accent">mcp-app</span>`:c}
                        </div>
                      </td>
                      <td class="muted">${g.description??""}</td>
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
    `}renderBackendsTab(){let e=new Map(this.endpointProbes.map(a=>[a.name,a])),t=this.queryResult?.rows??[],i=t.slice(0,Nr),s=this.queryResult?.schema?.map(a=>a.name)??(i[0]?Object.keys(i[0]):[]);return o`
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
        <h3><span>Query Instance Runner</span><span class="badge">max ${Nr} rows</span></h3>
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
              ${t.length>Nr||this.queryResult.truncated?o`<div class="muted">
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
                      <td class="mono muted">${Na(e.at_ms)}</td>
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
    `}};p([k({attribute:!1})],z.prototype,"transport",2),p([k({type:String})],z.prototype,"activeTab",2),p([k({type:String})],z.prototype,"markdownSource",2),p([k({type:String})],z.prototype,"initialQueryRef",2),p([k({type:String})],z.prototype,"defaultToolProfile",2),p([f()],z.prototype,"caps",2),p([f()],z.prototype,"loading",2),p([f()],z.prototype,"error",2),p([f()],z.prototype,"resolvedLinks",2),p([f()],z.prototype,"tools",2),p([f()],z.prototype,"toolProfile",2),p([f()],z.prototype,"agents",2),p([f()],z.prototype,"agentUsage",2),p([f()],z.prototype,"agentUsageNotice",2),p([f()],z.prototype,"runtimes",2),p([f()],z.prototype,"credentials",2),p([f()],z.prototype,"endpoints",2),p([f()],z.prototype,"endpointProbes",2),p([f()],z.prototype,"bindingProbes",2),p([f()],z.prototype,"packs",2),p([f()],z.prototype,"queryRef",2),p([f()],z.prototype,"queryParamsText",2),p([f()],z.prototype,"queryResult",2),p([f()],z.prototype,"queryError",2),p([f()],z.prototype,"probingEndpoints",2),p([f()],z.prototype,"probingBindings",2),p([f()],z.prototype,"runningQuery",2),p([f()],z.prototype,"webhookConfigured",2),p([f()],z.prototype,"webhookDeliveries",2);customElements.get("escurel-inspector-shell")||customElements.define("escurel-inspector-shell",z);function Jt(n){try{let r=JSON.parse(n.body??"{}");return r!==null&&typeof r=="object"&&!Array.isArray(r)?r:{}}catch{return{}}}function W(n){return typeof n=="string"?T(n,400):void 0}function Xt(n){return typeof n=="string"?me(n,8e3):void 0}function Y(n){return typeof n=="number"&&Number.isFinite(n)?n:void 0}function Hr(n){if(!Array.isArray(n))return;let r=new Set(["pending","in_progress","completed","blocked"]),e=n.flatMap(t=>{if(t===null||typeof t!="object")return[];let i=t;return typeof i.step!="string"||!r.has(i.status)?[]:[{step:T(i.step,300),status:i.status}]});return e.length?e:void 0}function qa(n){if(n===null||typeof n!="object")return;let r=n,e=Y(r.input_tokens),t=Y(r.output_tokens);if(e===void 0&&t===void 0)return;let i=Y(r.cost_usd),s=W(r.model);return{inputTokens:e??0,outputTokens:t??0,...i!==void 0?{costUsd:i}:{},...s?{model:s}:{}}}function Va(n){if(n===null||typeof n!="object")return;let r=n;if(!(typeof r.sha256!="string"||!r.sha256))return{records:Y(r.records)??0,bytes:Y(r.bytes)??0}}function qr(n,r){let e=n.find(i=>i.label_skill==="escurel:run"&&i.title==="run-finished");return(W(e?Jt(e).status:void 0)??W(r)??"running").trim().toLowerCase()}function Wa(n){for(let r of n){let e=r.provenance?.runner;if(e&&typeof e=="object"){let t=W(e.harness);if(t)return t}}}function ns(n,r){let e,t,i=Number.NEGATIVE_INFINITY,s=-1,a={},d=[],l=new Map;for(let[w,M]of r.entries()){if(M.label_skill!=="escurel:run")continue;let R=Jt(M);if(M.title==="run-inject"){let F=Y(R.n);if(F!==void 0&&typeof R.text=="string"&&!l.has(F)){let H=W(R.requested_by),D=re(M.at);l.set(F,{n:F,text:me(R.text,8192),...H?{requestedBy:H}:{},...D?{at:D}:{}})}}else if(M.title==="run-attempt"){let F=Y(R.attempt);F!==void 0&&d.push({n:F,startedAt:re(R.started_at),endedAt:re(R.ended_at),outcome:typeof R.outcome=="string"&&R.outcome.length>0?Tn(R.outcome,80):"unknown",error:Xt(R.error)})}else if(M.title==="run-progress"){let F=Hr(R.plan),H=Xt(R.note),D=J(M.at)?.getTime()??Number.NEGATIVE_INFINITY;(F||H)&&(D>i||D===i&&w>s)&&(F&&(e=F),H!==void 0&&(t=H),i=D,s=w)}else M.title==="run-finished"&&(a=R)}d.sort((w,M)=>w.n-M.n);let u=qa(a.usage),h=Va(a.transcript),g=qr(r,n?.state),v=["failed","dead_letter"].includes(g)&&[...new Set([W(a.reason),W(a.error),d.at(-1)?.error].map(w=>w?.trim()??"").filter(Boolean))].join(" \u2014 ")||void 0,m=r.filter(w=>w.label_skill==="escurel:run").map(w=>w.provenance?.runner?.skill_revision).find(w=>w&&typeof w=="object"),b=W(m?.page_id),y=W(m?.sha256),C=b&&y&&/^[a-f0-9]{64}$/.test(y)?{pageId:b,sha256:y,...m?.hash_kind==="stored_markdown"||m?.hash_kind==="effective_skill"?{hashKind:m.hash_kind}:{},...W(m?.version)?{version:W(m?.version)}:{}}:void 0;return{...C?{skillRevision:C}:{},runId:n?.id??r.find(w=>w.label_skill==="escurel:run"&&w.run_id!==null)?.run_id??"",status:g,tone:["failed","dead_letter","cancelled"].includes(g)?"failed":["running","processed","planned"].includes(g)?"run":"neutral",harness:W(n?.harness)??W(a.harness)??Wa(r),model:W(n?.model)??W(a.model),autonomy:W(n?.autonomy)??W(a.autonomy),targetPageId:W(n?.target_page_id)??W(a.target_page_id),traceId:W(n?.trace_id)??W(a.trace_id),producedPageId:W(a.produced_instance),startedAt:re(n?.started_at)??re(a.started_at),finishedAt:re(n?.finished_at)??re(a.finished_at),depth:Y(n?.depth)??Y(a.depth),attempts:d,maxAttempts:Y(n?.max_attempts)??Y(a.max_attempts),plan:Hr(a.plan)??e??Hr(n?.plan)??[],...t?{planNote:t}:{},summary:Xt(n?.summary)??Xt(a.summary),...v?{failure:v}:{},toolCallCount:Y(n?.tool_calls)??Y(a.tool_calls),calls:[],nextAfter:null,...u?{usage:u}:{},...h?{transcript:h}:{},injections:[...l.values()].sort((w,M)=>w.n-M.n)}}var ja=2200;function Ua(n){let r=i=>typeof i=="string"&&i!==""?me(i,ja):void 0,e=r(n.args_summary),t=r(n.result_summary);return{...e!==void 0?{argsSummary:e}:{},...t!==void 0?{resultSummary:t}:{}}}function Ga(n){return{seq:n.seq,tool:T(String(n.tool??""),120),status:T(String(n.status??""),60),errorCode:n.error_code==null?n.error_code:T(String(n.error_code),80),durationMs:Y(n.duration_ms)??0,bytes:{request:Y(n.request_bytes)??0,response:Y(n.response_bytes)??0},at:re(n.at)??n.at,...Ua(n),...Ka(n)}}function Vr(n,r){let e=n.calls.reduce((s,a)=>Math.max(s,a.seq),0),t=new Map(n.calls.map(s=>[s.seq,s]));for(let s of r.calls)t.set(s.seq,Ga(s));let i=r.calls.reduce((s,a)=>Math.max(s,a.seq),0);return{...n,calls:[...t.values()].sort((s,a)=>s.seq-a.seq),nextAfter:r.calls.length===0&&r.next_after===null?null:i>=e?r.next_after:n.nextAfter}}function Ka(n){let r=n.output;return!r||!["committed","proposed","discarded","unconfirmed"].includes(r.disposition)?{}:{output:{disposition:r.disposition,...typeof r.branch=="string"?{branch:T(r.branch,400)}:{},...typeof r.base_page_id=="string"?{basePageId:T(r.base_page_id,2048)}:{},...r.current_unavailable===!0?{currentUnavailable:!0}:{},...typeof r.page_id=="string"?{pageId:T(r.page_id,2048)}:{},...typeof r.version=="string"?{version:T(r.version,400)}:{},...typeof r.draft_id=="string"?{draftId:T(r.draft_id,400)}:{}}}}var Qa=new Set(["run-started","run-finished","run-planned","run-failed","run-cancelled","run-dead-letter","run-progress","run-heartbeat","run-attempt","run-inject"]);function Zt(n){return n.length>6?n.slice(-6):n}function Ya(n){return n.label_skill==="escurel:run"}function os(n,r){for(let e of n){if(Ya(e))continue;let t=(e.title??"").trim();if(t&&!Qa.has(t.toLowerCase())&&t!==r)return t}for(let e of n){let t=e.provenance?.runner;if(typeof t?.skill=="string"&&t.skill.trim()&&!t.skill.startsWith("escurel:"))return t.skill.trim();let i=e.provenance?.manual;if(typeof i?.skill=="string"&&i.skill.trim()&&!i.skill.startsWith("escurel:"))return i.skill.trim()}for(let e of n)if(e.label_skill&&!e.label_skill.startsWith("escurel:"))return e.label_skill;return"Run"}function Wr(n){let r=new Map,e=[];for(let t of n){let i=typeof t.run_id=="string"&&t.run_id.trim()?t.run_id.trim():void 0;if(!i)continue;let s=r.get(i);s?s.push(t):(r.set(i,[t]),e.push(i))}return e.map(t=>{let i=r.get(t),s=i[0];return{runId:t,shortId:Zt(t),title:os(i,t),status:xe(qr(i)),...s.at?{at:s.at}:{}}})}var Xa=new Set(["tool_call","tool_result","message","error","command"]);function Ja(n){return typeof n=="string"&&Xa.has(n)?n:"message"}function Za(n){let r=atob(n),e=Uint8Array.from(r,t=>t.charCodeAt(0));return new TextDecoder("utf-8").decode(e)}function ed(n){let r=n.split(/\r?\n/).filter(t=>t.trim().length>0),e;return r.map((t,i)=>{let s={};try{let h=JSON.parse(t);h&&typeof h=="object"&&!Array.isArray(h)&&(s=h)}catch{return{i,kind:"message",attempt:1,summary:t.slice(0,200)}}let a=typeof s.at_ms=="number"?s.at_ms:void 0;a!==void 0&&e===void 0&&(e=a);let d=a!==void 0&&e!==void 0?Math.max(0,a-e):void 0,l=typeof s.name=="string"?s.name:typeof s.tool=="string"?s.tool:void 0,u=typeof s.summary=="string"?s.summary:typeof s.text=="string"?s.text:t.slice(0,200);return{i,kind:Ja(s.kind),attempt:typeof s.attempt=="number"&&s.attempt>=1?s.attempt:1,...l?{name:l}:{},...typeof s.digest=="string"?{digest:s.digest}:{},summary:u,...d!==void 0?{offsetMs:d}:{}}})}function is(n,r){return r==="failed"||r==="dead_letter"||r==="error"?"failed":n==="run"?"run":n==="event"?"event":"neutral"}function td(n){switch(n.trim().toLowerCase()){case"running":return[{action:"cancel",label:"Cancel run",hint:"Stops the run. Work already done is kept.",enabled:!0}];case"planned":return[{action:"approve",label:"Approve plan",hint:"Runs the plan the agent wrote.",enabled:!0}];case"failed":return[{action:"retry",label:"Retry",hint:"Starts a new run. This attempt stays in history.",enabled:!0}];case"dead_letter":return[{action:"retry",label:"Retry",hint:"Starts a new run. This attempt stays in history.",enabled:!0},{action:"requeue",label:"Requeue",hint:"Puts the original event back in the queue.",enabled:!0}];case"cancelled":return[{action:"retry",label:"Retry",hint:"Starts a new run. This attempt stays in history.",enabled:!0}];default:return[]}}function rd(n){for(let r of n){let e=r.provenance?.manual;if(typeof e?.harness=="string"&&e.harness.trim())return e.harness.trim()}}function nd(n,r){if(typeof n?.skill=="string"&&n.skill.trim()&&!n.skill.startsWith("escurel:"))return n.skill.trim();for(let e of r){let t=e.provenance?.runner;if(typeof t?.skill=="string"&&t.skill.trim()&&!t.skill.startsWith("escurel:"))return t.skill.trim()}for(let e of r)if(e.label_skill&&!e.label_skill.startsWith("escurel:"))return e.label_skill}function jr(n){let r=new Map;for(let t of n)r.set(t.id,t);let e=new Map;for(let t of n){if(t.type!=="event")continue;let i=typeof t.approved_plan_run_id=="string"&&t.approved_plan_run_id.trim()?t.approved_plan_run_id.trim():void 0;if(!i)continue;let s=n.find(a=>a.type==="run"&&(a.parent===t.id||a.approved_plan_run_id===i));e.set(i,{approvalEventId:t.id,...s?{executingRunId:s.id}:{}})}for(let t of n){if(t.type!=="run")continue;let i=typeof t.approved_plan_run_id=="string"&&t.approved_plan_run_id.trim()?t.approved_plan_run_id.trim():void 0;if(!i)continue;let s=e.get(i);s?s.executingRunId||(s.executingRunId=t.id):e.set(i,{approvalEventId:t.parent??"",executingRunId:t.id})}return e}function id(n,r,e,t=[]){let i=e.find(b=>b.id===n&&b.type==="run"),s=ns(i,r),a=jr(e),d=s.status.trim().toLowerCase()==="planned"&&a.has(n),l=nd(i,r),u=s.harness??rd(r),h=ie(t),g=Sn({status:s.status,harness:u,heldBy:h.harnesses.length?{harnesses:h.harnesses}:void 0}),v=s.startedAt??re(r.find(b=>b.title==="run-started")?.at)??re(i?.at)??s.attempts[0]?.startedAt,m=s.finishedAt??re(r.find(b=>b.title==="run-finished")?.at);return{...s,runId:n,...l?{skill:l}:{},...u?{harness:u}:{},...v?{startedAt:v}:{},...m?{finishedAt:m}:{},controls:d?[]:td(s.status),...g?{steer:g}:{}}}function ss(n){return n==="run"?"run":n==="changeset"?"changeset":n==="draft"?"draft":"event"}function sd(n,r,e){return n==="run"?{open:"run",runId:r.id}:n==="draft"?{open:"review",draftId:r.id}:n==="changeset"?{open:"review",changesetId:r.id}:{open:"thread",rootEventId:e}}var as={event:"Event",run:"Run",changeset:"Changeset",draft:"Draft"};function od(n,r,e,t){return typeof r.title=="string"&&r.title.trim()?r.title:n==="run"?`${e??"Run"} \xB7 ${Zt(r.id)}`:t?O(t):n==="event"?r.id:`${as[n]} \xB7 ${Zt(r.id)}`}function ad(n,r,e=new Set){let t=jr(r),i=new Map;for(let x of r)i.set(x.id,x);let s=new Map;for(let x of r){if(x.type!=="draft")continue;let $=[x.target_page_id,x.produced_instance].find(L=>typeof L=="string"&&L.trim()!=="");if(!$)continue;let S;if(typeof x.run_id=="string"&&x.run_id.trim())S=x.run_id.trim();else if(x.parent){let L=i.get(x.parent);L?.type==="run"?S=L.id:L?.type==="changeset"&&(typeof L.run_id=="string"&&L.run_id.trim()?S=L.run_id.trim():L.parent&&i.get(L.parent)?.type==="run"&&(S=L.parent))}if(S){let L=s.get(S)??new Set;L.add($),s.set(S,L)}}let a=[...r];for(let x of r){if(x.type!=="run"||(x.state??"").toLowerCase()!=="processed")continue;let $=typeof x.produced_instance=="string"&&x.produced_instance.trim()?x.produced_instance.trim():void 0;$&&(s.get(x.id)?.has($)||a.push({id:`page:${x.id}:${$}`,type:"draft",parent:x.id,state:"promoted",title:O($),skill:vr($),target_page_id:$,produced_instance:$,_synthetic_page:!0}))}let d=new Map;for(let x of a)d.set(x.id,x);let l=new Map;for(let x of a){let $=x.parent&&d.has(x.parent)?x.parent:null;if($){let S=l.get($)??[];S.push(x.id),l.set($,S)}}let u=new Map,h=(x,$=new Set)=>{if(u.has(x))return u.get(x);if($.has(x))return 0;$.add(x);let S=d.get(x)?.parent,L=S&&d.has(S)?h(S,$)+1:0;return u.set(x,L),L},g=x=>{let $=new Set([x]),S=d.get(x)?.parent;for(;S&&d.has(S)&&!$.has(S);){if(e.has(S))return!0;$.add(S),S=d.get(S)?.parent}return!1},v=x=>{let $=d.get(x);if($&&ss($.type)==="run"){let S=($.state??"").toLowerCase();return S==="running"?"claimed":t.has(x)||["processed","done","succeeded","failed","dead_letter","cancelled","approved"].includes(S)?"processed":void 0}},m=(x,$=new Set)=>{if($.has(x))return;$.add(x);let S=l.get(x)??[];for(let L of S){let U=v(L);if(U==="processed")return"processed";let q=m(L,$);if(q==="processed")return"processed";if(U==="claimed"||q==="claimed")return"claimed"}},b=a.map(x=>{let $=ss(x.type),S=x.parent&&d.has(x.parent)?x.parent:null,L=l.get(x.id)??[],U=x._synthetic_page===!0,q=[x.produced_instance,x.instance_page_id,x.target_page_id].find(K=>typeof K=="string"&&K.trim()!==""),te=typeof x.skill=="string"&&x.skill.trim()?x.skill.trim():typeof x.label_skill=="string"&&x.label_skill.trim()?x.label_skill.trim():q&&$==="draft"?vr(q):void 0,de=od($,x,te,q),we=[];if(U)we.push("Applied directly");else{te&&!de.startsWith(te)&&we.push(te);let K=Z(x.at??x.started_at??x.created_at);K&&we.push(K)}let j=x.state??null;if($==="run"&&(j??"").toLowerCase()==="planned"&&t.has(x.id))j="approved";else if($==="event"&&(!j||["inbox","waiting","queued"].includes(j.toLowerCase()))){let K=m(x.id);K==="processed"?j="processed":K==="claimed"&&(j="claimed")}let Jr=S!==null&&d.get(S)?.type==="changeset",nr=Qi($,j,Jr),$s=nr?"needs-you":U?"normal":Yi($,j),Je=L.map(K=>d.get(K)).filter(K=>K?.type==="draft"),_s=typeof x.drafts=="number"?x.drafts:Je.length,Zr=$==="changeset"?{...typeof x.author=="string"&&x.author.trim()?{author:x.author.trim()}:{},...Je[0]?.created_at&&typeof Je[0].created_at=="string"?{at:Je[0].created_at}:{},drafts:Je.map(K=>({id:K.id,title:O(typeof K.target_page_id=="string"?K.target_page_id:"")||Zt(K.id)}))}:void 0,en=$==="changeset"&&j==="open"?{drafts:_s,changesetId:x.id}:$==="draft"&&j==="open"&&!Jr&&!x.changeset_id?{drafts:1,draftId:x.id}:void 0,Ts=$==="draft"&&j==="promoted"&&q?{open:"page",pageId:q}:sd($,x,n),tn=U?"applied":$==="run"?x.manual_mode==="plan"?"plan run":"run":$==="event"&&x.approved_plan_run_id?"approval":void 0;return{id:x.id,kind:$,parent:S,children:L,state:j,tone:is($,j),title:de,...tn?{subtitle:tn}:{},meta:we,...te?{skill:te}:{},...q?{pageId:q}:{},...$==="run"?{runId:x.id}:{},...nr?{needsYou:nr}:{},emphasis:$s,...Zr?{changeset:Zr}:{},...en?{gate:en}:{},chips:j?[{text:j,tone:is($,j)}]:[],target:Ts,collapsible:L.length>0}}),y=new Map;for(let x of b){let $=h(x.id),S=y.get($)??[];S.push(x),y.set($,S)}let C=[...y.keys()].sort((x,$)=>x-$),w=240,M=48,R=22,F=32,H=48,D=x=>x.needsYou?172:x.emphasis==="compact"?64:132,Ee=[],P=new Map,he=[],ge=H+132;for(let x of C){let $=y.get(x)??[],S=F+x*(w+M),L=[...new Set($.map(q=>q.kind!=="draft"?as[q.kind]:d.get(q.id)?._synthetic_page===!0?"Page":"Draft"))].join(" / ");$.some(q=>!g(q.id))&&he.push({label:L,x:S});let U=H;$.forEach(q=>{let te=g(q.id),de=D(q),we=U;te||(U+=de+R);let j={id:q.id,column:x,x:S,y:we,width:w,height:de,hidden:te};Ee.push(j),P.set(q.id,j),!te&&we+de>ge&&(ge=we+de)})}let Ye=[];for(let x of b){if(!x.parent)continue;let $=P.get(x.parent),S=P.get(x.id);if(!$||!S||S.hidden)continue;let L=$.x+$.width,U=$.y+$.height/2,q=S.x,te=S.y+S.height/2,de=(L+q)/2;Ye.push({from:$.id,to:S.id,path:`M ${L} ${U} C ${de} ${U}, ${de} ${te}, ${q} ${te}`,style:x.kind==="draft"?"promoted":"solid"})}let Xe={};for(let x of b){let $=h(x.id),S=y.get($)??[],L=S.findIndex(q=>q.id===x.id),U={};x.parent&&(U.back=x.parent),x.children[0]&&!e.has(x.id)&&(U.next=x.children[0]),L>0&&S[L-1]&&(U.up=S[L-1].id),L>=0&&L+1<S.length&&S[L+1]&&(U.down=S[L+1].id),Xe[x.id]=U}let xs=Math.max(420,F*2+C.length*w+Math.max(0,C.length-1)*M),ys=Ee[0]?.id??n,ks={rootEventId:n,nodes:b,columns:he.map(x=>x.label),loadingMore:!1},ws={nodes:Ee,wires:Ye,bounds:{width:xs,height:Math.max(240,ge+32)},columnHeaders:he,lanes:[{index:0,y:H,height:Math.max(96,ge-H)}]};return{view:ks,layout:ws,focus:{first:ys,steps:Xe}}}var N=class extends E{constructor(){super(...arguments);this.initialRunId="";this.hideHeader=!1;this.pushActive=!1;this.recentRuns=[];this.runFilter="";this.runnerPaused=!1;this.subTab="detail";this.loading=!1;this.discovered=!1;this.runIdInput="";this.runtimes=[];this.skills=[];this.triggerOpen=!1;this.runnerActionPending=!1;this.selectedThreadNodeId="";this.approving=!1;this.loadGeneration=0;this.refreshing=!1;this.pendingPushRefresh=!1;this.collapsed=new Set;this.livePollStartedAt=0;this.lastLiveSignature=""}static{this.styles=[B,A`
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
        min-width: 220px;
        padding: 10px 12px;
        border-radius: 8px;
        border: 1px solid var(--escurel-border);
        background: var(--vscode-editor-background);
        box-shadow: 0 8px 24px rgba(15, 23, 42, 0.14);
        display: flex;
        flex-direction: column;
        gap: 6px;
      }

      .runner-popover-harnesses {
        display: flex;
        flex-wrap: wrap;
        gap: 4px;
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
    `]}disconnectedCallback(){this.stopLivePolling(),super.disconnectedCallback()}stopLivePolling(){this.livePollTimer!==void 0&&(clearInterval(this.livePollTimer),this.livePollTimer=void 0),this.livePollStartedAt=0}shouldPollLive(){let e=this.lineage?.nodes??[];return this.runView?.status==="running"||e.some(i=>i.type==="run"&&i.state==="running")?!0:!!(this.approvedPlanInfo&&(!this.approvedPlanInfo.executingRunId||e.some(i=>i.id===this.approvedPlanInfo?.executingRunId&&i.state==="running")))}ensureLivePolling(e){if(!e||this.pushActive){this.stopLivePolling();return}this.livePollTimer===void 0&&(this.livePollStartedAt=Date.now(),this.livePollTimer=setInterval(()=>{if(this.pushActive||Date.now()-this.livePollStartedAt>12e4){this.stopLivePolling();return}this.refreshLive()},2500))}async fetchFullLineage(e){if(!this.transport?.listLineage)return{root_event_id:e,nodes:[]};let t=new Map,i;for(let s=0;s<20;s+=1){let a=await this.transport.listLineage({root_event_id:e,...i?{cursor:i}:{}}).catch(()=>null);if(!a)break;for(let d of a.nodes??[]){let l=t.get(d.id);if(!l)t.set(d.id,{...d});else{let u=Object.fromEntries(Object.entries(d).filter(([,h])=>h!=null));t.set(d.id,{...l,...u})}}if(!a.next_cursor||a.next_cursor===i)break;i=a.next_cursor}return{root_event_id:e,nodes:[...t.values()]}}emitCountsChangedIfSettled(e){let t=e.map(i=>`${i.id}:${i.state??""}`).sort().join("|");this.lastLiveSignature&&t!==this.lastLiveSignature&&this.dispatchEvent(new CustomEvent("escurel-counts-changed",{detail:{},bubbles:!0,composed:!0})),this.lastLiveSignature=t}willUpdate(e){e.has("initialRunId")&&this.initialRunId&&this.runIdInput!==this.initialRunId&&(this.runIdInput=this.initialRunId)}updated(e){e.has("pushActive")&&(this.pushActive?this.stopLivePolling():this.ensureLivePolling(this.shouldPollLive())),this.transport&&(e.has("transport")||e.has("initialRunId"))&&(this.initialRunId?queueMicrotask(()=>void this.loadRun(this.initialRunId)):e.has("transport")&&queueMicrotask(()=>void this.discoverRuns()))}notifyPushEvent(e){if(this.transport){if(this.loading||this.refreshing){this.pendingPushRefresh=!0;return}this.refreshLive()}}reportError(e){this.error=e}async fetchRecentEvents(){let e={events:[],has_more:!1},t=this.transport?.listEvents?await this.transport.listEvents({label_skill:"escurel:run",newest_first:!0,limit:25}).catch(()=>e):e;return t.events?.length||!this.transport?.listInbox?t.events??[]:(await this.transport.listInbox({limit:25}).catch(()=>e)).events??[]}async refreshLive(){if(!this.transport||this.loading||this.refreshing)return;let e=this.runView?.runId;if(!e){this.recentRuns.length===0&&!this.runIdInput.trim()&&await this.discoverRuns();return}this.refreshing=!0;try{let t=await this.fetchRecentEvents();t.length&&(this.recentRuns=Wr(t)),await this.loadRun(e,{inPlace:!0})}finally{this.refreshing=!1,this.pendingPushRefresh&&(this.pendingPushRefresh=!1,queueMicrotask(()=>void this.refreshLive()))}}async discoverRuns(){if(this.transport){this.loading=!0,this.error=void 0;try{let[e,t]=await Promise.all([this.transport.listRuntimes?this.transport.listRuntimes().catch(()=>({runtimes:[]})):Promise.resolve({runtimes:[]}),this.transport.listSkills().catch(()=>[])]);this.runtimes=e.runtimes??[],this.skills=t,this.recentRuns=Wr(await this.fetchRecentEvents()),this.discovered=!0;let i=this.recentRuns[0]?.runId;i?(this.runIdInput=i,await this.loadRun(i)):(this.runView=void 0,this.threadView=void 0,this.threadLayout=void 0,this.threadFocus=void 0,this.transcript=void 0,this.cachedTranscript=void 0)}catch(e){this.error=e instanceof Error?e.message:String(e),this.discovered=!0}finally{this.loading=!1,this.pendingPushRefresh&&!this.refreshing&&(this.pendingPushRefresh=!1,queueMicrotask(()=>void this.refreshLive()))}}}async fetchTranscriptState(e){if(!this.transport?.fetchRunTranscript)return{status:"absent",message:"Transcripts are not exposed by this server."};try{let t=await this.transport.fetchRunTranscript(e);if(t?.blob?.bytes_base64){let i=Za(t.blob.bytes_base64);return{status:"ready",records:ed(i)}}return{status:"absent",message:"No transcript stored for this run."}}catch(t){let i=X(t),s=(t instanceof Me?t.code:void 0)??i;return s.includes("transcript_absent")?{status:"absent",message:"No transcript stored for this run."}:s.includes("transcript_expired")?{status:"expired",message:"This run transcript is past its retention window."}:s.includes("run_not_found")?{status:"not-found",message:"Transcript unavailable for this run."}:{status:"error",message:i}}}async loadRun(e,t={}){let i=e.trim();if(!this.transport||!i)return;let s=t.inPlace===!0,a=s?this.loadGeneration:++this.loadGeneration;s||(this.loading=!0,this.error=void 0,this.runIdInput=i,this.cachedTranscript=void 0,this.runView=void 0,this.threadView=void 0,this.threadLayout=void 0,this.threadFocus=void 0,this.transcript=void 0,this.rootEventId=void 0,this.runPageId=void 0,this.lineage=void 0,this.collapsed=new Set,this.steerReplyState=void 0,this.selectedThreadNodeId="",this.approvedPlanInfo=void 0);try{let[d,l]=await Promise.all([this.transport.listEvents?.({run_id:i})??Promise.resolve({events:[],has_more:!1}),this.transport.listRuntimes?this.transport.listRuntimes().catch(()=>({runtimes:this.runtimes})):Promise.resolve({runtimes:this.runtimes})]);if(a!==this.loadGeneration)return;this.runtimes=l.runtimes??this.runtimes;let u=d.events.find(D=>D.root_event_id)?.root_event_id??d.events[0]?.event_id;this.rootEventId=u;let h=d.events.find(D=>D.title==="run-started")??d.events[0];this.runPageId=h?.instance_page_id??d.events.find(D=>D.instance_page_id)?.instance_page_id??void 0;let g=u?await this.fetchFullLineage(u):{root_event_id:i,nodes:[]};if(a!==this.loadGeneration)return;let v=this.transport.getRunToolCalls?await this.transport.getRunToolCalls({run_id:i,limit:100}).catch(()=>({run_id:i,calls:[],next_after:null})):{run_id:i,calls:[],next_after:null};if(a!==this.loadGeneration)return;let m=id(i,d.events,g.nodes??[],this.runtimes),b=s?this.runView:void 0,y=Vr(b?{...m,calls:b.calls,nextAfter:b.nextAfter}:m,v);this.runView=y;let C=g.nodes??[];this.approvedPlanInfo=jr(C).get(i),this.lineage=u&&C.length?{rootEventId:u,nodes:C}:void 0,this.layoutThread(),this.emitCountsChangedIfSettled(C),y.status==="running"||C.some(D=>D.type==="run"&&D.state==="running")?this.ensureLivePolling(!0):this.approvedPlanInfo&&(!this.approvedPlanInfo.executingRunId||C.some(D=>D.id===this.approvedPlanInfo?.executingRunId&&D.state==="running"))?this.ensureLivePolling(!0):s&&this.ensureLivePolling(!1);let M=os(d.events,i),R=M!=="Run"?M:y.skill??M,F=this.approvedPlanInfo&&y.status.trim().toLowerCase()==="planned"?"approved":xe(y.status);if(this.recentRuns=this.recentRuns.map(D=>D.runId===i?{...D,title:R,status:F}:D),s&&this.cachedTranscript?.status==="ready"&&y.status!=="running")return;let H=await this.fetchTranscriptState(i);if(a!==this.loadGeneration)return;this.cachedTranscript=H,this.transcript=H,this.discovered=!0}catch(d){if(a!==this.loadGeneration||s)return;this.error=X(d)}finally{a===this.loadGeneration&&(this.loading=!1,!s&&this.pendingPushRefresh&&!this.refreshing&&(this.pendingPushRefresh=!1,queueMicrotask(()=>void this.refreshLive())))}}layoutThread(){let e=this.lineage?ad(this.lineage.rootEventId,this.lineage.nodes,this.collapsed):void 0;this.threadView=e?.view,this.threadLayout=e?.layout,this.threadFocus=e?.focus}askHost(e,t,i){this.dispatchEvent(new CustomEvent(e,{detail:t,bubbles:!0,composed:!0,cancelable:!0}))&&(this.controlBanner={tone:"warn",text:`This view cannot open it here. ${i}`})}openPage(e){e&&this.askHost("escurel-open-page",{pageId:e},`Page: ${e}`)}openDraft(e){this.askHost("escurel-review-draft",{draftId:e},`Draft: ${e}`)}viewSkill(e){e&&this.askHost("escurel-view-skill",{skill:e},`Skill: ${e}`)}async loadMoreCalls(e){let t=this.runView;if(!t||!this.transport?.getRunToolCalls)return;let i=this.loadGeneration;try{let s=await this.transport.getRunToolCalls({run_id:t.runId,limit:100,after:e});i===this.loadGeneration&&this.runView&&(this.runView=Vr(this.runView,s))}catch(s){if(i!==this.loadGeneration||!this.runView)return;this.controlBanner={tone:"error",text:`Could not load more steps: ${X(s)}`},this.runView={...this.runView}}}async handleThreadMessage(e){let t="nodeId"in e?this.threadView?.nodes.find(i=>i.id===e.nodeId):void 0;switch(e.type){case"toggle-collapse":this.collapsed.delete(e.nodeId)||this.collapsed.add(e.nodeId),this.layoutThread();return;case"expand-all":this.collapsed.clear(),this.layoutThread();return;case"open-node":if(!t)return;t.target.open==="run"?await this.showRun(t.target.runId):t.target.open==="page"&&t.target.pageId?this.openPage(t.target.pageId):t.target.open==="review"&&t.target.draftId?this.openDraft(t.target.draftId):this.openPage(t.pageId);return;case"select-node":this.selectedThreadNodeId=e.nodeId;return;case"open-link":e.link==="skill"?this.viewSkill(t?.skill):e.link==="page"?this.openPage(t?.pageId):e.link==="run"&&t?.runId?await this.showRun(t.runId):e.link==="review"&&t?.kind==="draft"&&this.openDraft(t.id);return;case"view-skill":this.viewSkill(e.skill);return;case"open-wikilink":this.askHost("escurel-wikilink",{wikilink:e.wikilink},`Link: ${e.wikilink}`);return;case"start-skill":this.triggerOpen=!0;return;case"promote":case"discard":e.draftId&&this.openDraft(e.draftId);return;case"run-control":e.runId&&await this.handleRunMessage({type:"run-control",action:e.action,runId:e.runId});return;case"refresh":await this.refreshLive();return;case"ready":return;default:}}async showRun(e){this.subTab="detail",this.runView?.runId!==e&&await this.loadRun(e)}async dispatchControl(e){return this.transport?this.transport.sendRunControl?this.transport.sendRunControl(e):Tt(this.transport,e):{kind:"refused",message:"No transport connected."}}async runTenantControl(e){if(!this.runnerActionPending){this.runnerActionPending=!0,this.controlBanner=void 0;try{let t=await this.dispatchControl({action:e});t.kind==="refused"?this.controlBanner={tone:"error",text:t.message}:t.kind==="result"?(this.runnerPaused=e==="pause",this.controlBanner={tone:"ok",text:at(t.result)}):t.kind==="timeout"&&(this.runnerPaused=e==="pause",this.controlBanner={tone:"warn",text:t.lookupFailed?"Control sent, but the answer could not be read.":"Control sent. Waiting for runner to act."})}finally{this.runnerActionPending=!1}}}async handleRunMessage(e){if(!(!e||typeof e!="object"))switch(e.type){case"load-transcript":{if(this.cachedTranscript&&this.cachedTranscript.status!=="error")this.transcript={...this.cachedTranscript};else if(this.runIdInput.trim()){let t=await this.fetchTranscriptState(this.runIdInput.trim());this.cachedTranscript=t,this.transcript=t}else this.transcript={status:"absent",message:"No run selected."};return}case"open-thread":this.subTab="thread";return;case"open-page":this.openPage(e.pageId);return;case"open-produced":this.openPage(this.runView?.producedPageId);return;case"open-output":{let t=this.runView?.calls.find(i=>i.seq===e.seq)?.output;t?.draftId?this.openDraft(t.draftId):this.openPage(t?.branch?t.basePageId:t?.pageId);return}case"view-skill":this.viewSkill(e.skill);return;case"propose-skill-improvement":{let t=this.runView?.skill;t&&this.askHost("escurel-propose-skill-improvement",{skill:t,runId:this.runView.runId},`Skill: ${t}`);return}case"load-more-calls":await this.loadMoreCalls(e.after);return;case"ready":return;case"refresh":this.runIdInput.trim()?await this.loadRun(this.runIdInput.trim()):await this.discoverRuns();return;case"copy-run-id":this.runIdInput&&await navigator.clipboard?.writeText(this.runIdInput).catch(()=>{});return;case"copy-trace-id":await navigator.clipboard?.writeText(e.traceId).catch(()=>{});return;case"steer":{let t=this.runView?.runId??this.runIdInput.trim();if(!t)return;let i=await this.dispatchControl({action:"inject",runId:t,text:e.text}),s=Rn(i);this.steerReplyState=s,this.controlBanner={tone:s.sent?"ok":"error",text:s.message};return}case"run-control":{let t=e.runId||this.runView?.runId||this.runIdInput.trim();if(e.action==="approve"){if(this.approving)return;if(!this.transport?.captureEvent){this.controlBanner={tone:"error",text:"This transport does not support approving plans."};return}let a=this.runView?.skill;if(!a||a.startsWith("escurel:")){this.controlBanner={tone:"error",text:"Cannot approve plan: skill name is unavailable for this run."};return}if(!t){this.controlBanner={tone:"error",text:"Cannot approve plan: run id is unavailable."};return}this.approving=!0;try{let d=this.lineage?.nodes.find(M=>M.id===this.rootEventId),l=this.lineage?.nodes.find(M=>M.id===t),u=(typeof l?.parent=="string"&&l.parent.trim()?l.parent.trim():void 0)??this.rootEventId,h=typeof d?.title=="string"&&d.title.trim()?d.title.trim():"",g="",v;if(u&&this.transport.listEvents){let R=(await this.transport.listEvents({event_id:u}).catch(()=>({events:[],has_more:!1}))).events[0];R&&(R.title?.trim()&&(h=R.title.trim()),R.body?.trim()&&(g=R.body.trim()),R.instance_page_id?.trim()&&(v=R.instance_page_id.trim()))}let m=this.runView?.targetPageId||this.runPageId||v||(typeof d?.instance_page_id=="string"?d.instance_page_id:void 0),b=h?h.startsWith("Approve:")?h:`Approve: ${h}`:void 0,y=In({skill:a,...m?{pageId:m}:{},planRunId:t,...this.runView?.harness?{harness:this.runView.harness}:{},...b?{title:b}:{},...g?{body:g}:{}}),C=await this.transport.captureEvent(y);this.controlBanner={tone:"ok",text:`Plan approved; queued event ${C.event_id}.`,...C.run_id?{newRunId:C.run_id}:{}};let w=await this.fetchRecentEvents();w.length&&(this.recentRuns=Wr(w)),this.runIdInput.trim()&&await this.loadRun(this.runIdInput.trim(),{inPlace:!0}),this.ensureLivePolling(!0),this.dispatchEvent(new CustomEvent("escurel-run-triggered",{bubbles:!0,composed:!0,detail:{source:"runs-approve",eventId:C.event_id,runId:C.run_id}})),this.dispatchEvent(new CustomEvent("escurel-counts-changed",{detail:{},bubbles:!0,composed:!0}))}catch(d){this.controlBanner={tone:"error",text:d instanceof Error?d.message:String(d)}}finally{this.approving=!1}return}let i;if(e.action==="cancel"&&t)i={action:"cancel",runId:t};else if(e.action==="retry"&&t)i={action:"retry",runId:t};else if(e.action==="requeue"){let a=this.rootEventId;if(!a){this.controlBanner={tone:"error",text:"Cannot requeue: root event ID is unavailable for this run."};return}i={action:"requeue",eventId:a}}if(!i)return;let s=await this.dispatchControl(i);s.kind==="refused"?this.controlBanner={tone:"error",text:s.message}:s.kind==="result"?(this.controlBanner={tone:s.result.outcome==="refused"?"error":"ok",text:at(s.result),...s.result.newRunId?{newRunId:s.result.newRunId}:{}},s.result.outcome!=="refused"&&(i.action==="retry"||i.action==="requeue")&&this.dispatchEvent(new CustomEvent("escurel-run-triggered",{bubbles:!0,composed:!0,detail:{source:`runs-${i.action}`,runId:s.result.newRunId}})),this.runIdInput.trim()&&await this.loadRun(this.runIdInput.trim())):s.kind==="timeout"&&(this.controlBanner={tone:"warn",text:s.lookupFailed?"Request sent, but the answer could not be read.":"Request sent. The runner acts on it as it polls."});return}default:}}renderThreadSelectionBar(){let e=this.threadView?.nodes.find(i=>i.id===this.selectedThreadNodeId);if(!e)return c;let t=e.chips[0]?gt(e.chips[0].text).text:"";return o`<div class="thread-action-bar" role="region" aria-label="Selected node actions">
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
            ${s.chips[0]?o`<span class="muted">${gt(s.chips[0].text).text}</span>`:c}
          </button>
        `)}
      ${t?o`<button
            type="button"
            class="link-btn"
            @click=${()=>{this.subTab="thread"}}
          >
            View full graph (${e.length} nodes) →
          </button>`:c}
    </div>`}render(){let e=!this.loading&&!this.runView&&this.discovered,t=!!(this.threadView&&this.threadLayout&&this.threadFocus),i=ie(this.runtimes),s=i.onlineCount>0,a=this.runFilter.trim().toLowerCase(),d=a?this.recentRuns.filter(h=>h.title.toLowerCase().includes(a)||h.runId.toLowerCase().includes(a)||h.status.toLowerCase().includes(a)):this.recentRuns,l=this.loading||this.runnerActionPending||this.approving,u=this.approving?"Approving plan\u2026":this.runnerActionPending?this.runnerPaused?"Resuming runner\u2026":"Pausing runner\u2026":`Loading run ${this.runIdInput||""}\u2026`.trim();return o`
      ${l?o`<div class="escurel-progress-bar" role="progressbar" aria-label=${u}></div>`:c}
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
            ${i.onlineRunners.length?i.onlineRunners.map(h=>o`<span class="muted">${h.runner_id}</span>`):o`<span class="muted">No active local or external runner connected.</span>`}
            ${i.harnesses.length?o`<div class="runner-popover-harnesses">
                  ${i.harnesses.map(h=>o`<span class="badge accent">${h.name}</span>`)}
                </div>`:c}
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
                <span class="run-list-meta" title=${h.at?Z(h.at):h.runId}>${h.at?De(h.at):h.shortId}</span>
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
                    <escurel-run-detail
                      .view=${this.runView}
                      .transcript=${this.transcript}
                      .steerReply=${this.steerReplyState}
                      @escurel-message=${h=>void this.handleRunMessage(h.detail)}
                    ></escurel-run-detail>
                  </div>`:c:t?o`<div class="thread-pane">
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
    `}};p([k({attribute:!1})],N.prototype,"transport",2),p([k({type:String})],N.prototype,"initialRunId",2),p([k({type:Boolean})],N.prototype,"hideHeader",2),p([k({type:Boolean})],N.prototype,"pushActive",2),p([f()],N.prototype,"recentRuns",2),p([f()],N.prototype,"runFilter",2),p([f()],N.prototype,"runnerPaused",2),p([f()],N.prototype,"runView",2),p([f()],N.prototype,"transcript",2),p([f()],N.prototype,"threadView",2),p([f()],N.prototype,"threadLayout",2),p([f()],N.prototype,"threadFocus",2),p([f()],N.prototype,"subTab",2),p([f()],N.prototype,"loading",2),p([f()],N.prototype,"discovered",2),p([f()],N.prototype,"error",2),p([f()],N.prototype,"runIdInput",2),p([f()],N.prototype,"rootEventId",2),p([f()],N.prototype,"runPageId",2),p([f()],N.prototype,"runtimes",2),p([f()],N.prototype,"skills",2),p([f()],N.prototype,"controlBanner",2),p([f()],N.prototype,"steerReplyState",2),p([f()],N.prototype,"triggerOpen",2),p([f()],N.prototype,"runnerActionPending",2),p([f()],N.prototype,"selectedThreadNodeId",2),p([f()],N.prototype,"approving",2),p([f()],N.prototype,"approvedPlanInfo",2);customElements.get("escurel-runs-panel")||customElements.define("escurel-runs-panel",N);function dd(n){return n.map((r,e)=>{let t=r.metadata??{},i=typeof t.run_id=="string"?t.run_id:void 0;return r.role==="assistant"?{kind:"assistant",key:r.msg_id??`row-${e}`,text:r.content,ts:r.ts,status:"ok",...i?{runId:i}:{},drafts:[]}:{kind:"user",key:r.msg_id??`row-${e}`,text:r.content,ts:r.ts}})}var ke=class extends E{constructor(){super(...arguments);this.channel="#supply-chain";this.channels=["#supply-chain","#ops","#general"];this.messages=[];this.sending=!1;this.newChatCounter=1}static{this.styles=[B,A`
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
    `]}updated(e){(e.has("transport")||e.has("channel"))&&this.transport&&queueMicrotask(()=>void this.loadMessages())}async loadMessages(){if(this.transport?.listMessages){this.error=void 0;try{let e=await this.transport.listMessages({chat_group_id:this.channel,limit:100,direction:"asc"});this.messages=e.messages??[]}catch(e){this.error=e instanceof Error?e.message:String(e)}}}async sendMessage(e){let t=e.trim();if(!(!t||!this.transport?.appendMessage||this.sending)){this.sending=!0,this.error=void 0;try{await this.transport.appendMessage({chat_group_id:this.channel,role:"user",content:t}),await this.loadMessages()}catch(i){this.error=i instanceof Error?i.message:String(i)}finally{this.sending=!1}}}async handleChatMessage(e){if(!(!e||typeof e!="object"))switch(e.type){case"send":await this.sendMessage(e.text);return;case"open-conversation":this.channels.includes(e.key)&&(this.channel=e.key);return;case"new-chat":{let t=`#chat-${this.newChatCounter++}`;this.channels=[...this.channels,t],this.messages=[],this.channel=t;return}case"show-run":{let t=this.buildChatState().rows.find(i=>i.key===e.key);t?.kind==="assistant"&&t.runId&&this.dispatchEvent(new CustomEvent("escurel-open-run",{detail:{runId:t.runId},bubbles:!0,composed:!0}));return}case"open-wikilink":this.dispatchEvent(new CustomEvent("escurel-wikilink",{detail:e.wikilink,bubbles:!0,composed:!0}));return;case"review-draft":this.dispatchEvent(new CustomEvent("escurel-review-draft",{detail:{key:e.key,index:e.index},bubbles:!0,composed:!0}));return;default:return}}buildChatState(){return{status:"ready",recent:this.channels.map(e=>({key:e,title:e,when:""})),current:{key:this.channel,title:this.channel},rows:dd(this.messages),focus:[],canSend:!this.sending}}render(){return o`
      ${this.error?o`<div class="error-box">${this.error}</div>`:c}
      <div class="chat-host">
        <escurel-chat
          .state=${this.buildChatState()}
          @escurel-message=${e=>void this.handleChatMessage(e.detail)}
        ></escurel-chat>
      </div>
    `}};p([k({attribute:!1})],ke.prototype,"transport",2),p([k({type:String})],ke.prototype,"channel",2),p([k({type:Array})],ke.prototype,"channels",2),p([f()],ke.prototype,"messages",2),p([f()],ke.prototype,"sending",2),p([f()],ke.prototype,"error",2);customElements.get("escurel-chat-panel")||customElements.define("escurel-chat-panel",ke);var ds=600;function ue(n){return typeof n=="string"?me(n,ds).trim():""}function Ur(n){let r=(n.body??"").trim();if(n.label_skill!=="escurel:run")return r==="{}"||r==="[]"||r==="null"?"":me(r,ds);let e=Jt(n);switch(n.title){case"run-started":return"Run started.";case"run-attempt":{let t=ue(e.outcome)||"ended",i=Vt(e.started_at,e.ended_at),s=ue(e.error);return`Attempt ${typeof e.attempt=="number"?e.attempt:"?"} ${t}${i?` after ${i}`:""}${s?`: ${s}`:"."}`}case"run-finished":{let t=ue(e.status),i=ue(e.summary)||ue(e.reason)||ue(e.error);return[`Run ${t?xe(t):"finished"}.`,i].filter(Boolean).join(" ")}case"run-progress":{let t=Array.isArray(e.plan)?e.plan:[],i=t.filter(s=>s?.status==="completed").length;return t.length?`Progress: ${i} of ${t.length} steps done.`:"The agent reported progress."}case"run-inject":return ue(e.text)?`Message to the agent: ${ue(e.text)}`:"A message was sent to the agent.";default:return ue(e.summary)||ue(e.reason)}}function Gr(n){let r=(n.body??"").trim();return r.startsWith("{")&&r!=="{}"}var ld=["summary","message","text","body","description","title","reason"];function ft(n){return n.replace(/```[\s\S]*?```/g," ").replace(/^\s*---\s*[\s\S]*?\s*---\s*/," ").replace(/---\s*(?:title|name|id|skill|kind)\s*:[\s\S]*?---\s*/gi," ").replace(/\[\[[^\]|#]+::[^\]|#]+(?:#[^\]|]*)?\|([^\]]+)\]\]/g,"$1").replace(/\[\[[^\]|#]+::([^\]|#]+)(?:#[^\]|]*)?\]\]/g,(r,e)=>String(e).replace(/[_-]+/g," ").trim()).replace(/`([^`]*)`/g,"$1").replace(/^\s*#{1,6}\s+/gm,"").replace(/[*_~>|]+/g," ").replace(/\[([^\]]+)\]\([^)]*\)/g,"$1").replace(/\s+/g," ").trim()}function Qr(n){let r=(n.body??"").trim();if(!r)return"";if(n.mime==="application/json"||r.startsWith("{")||r.startsWith("["))try{let t=JSON.parse(r);if(t&&typeof t=="object"&&!Array.isArray(t)){let i=t,s=[];for(let a of ld){let d=i[a];typeof d=="string"&&d.trim()&&s.push(d.trim())}return ft(s.join(" "))}return""}catch{}return ft(r)}function ps(n){let r=ft(n.title??""),e=Qr(n).slice(0,240).trim();return[r,e].filter(Boolean).join(" ").replace(/\s+/g," ").trim().slice(0,320).trim()}function Qe(n,r=280){let e=Qr(n);return e?e.length>r?`${e.slice(0,r-1).trimEnd()}\u2026`:e:""}function Yr(n){let r=[],e=new Set,t=/\[\[([^\]|#]+::[^\]|#]+)(?:#[^\]|]*)?(?:\|[^\]]*)?\]\]/g,i;for(;(i=t.exec(n))!==null;){let s=i[1].trim();!s||e.has(s)||(e.add(s),r.push(s))}return r}function us(n){if(n.source!=="ingest")return;let r=n.provenance;if(!r||typeof r!="object")return;let e=r.blob_id;if(typeof e!="string")return;let t=e.replace(/^sha256:/i,"").trim().toLowerCase();if(!/^[0-9a-f]{12,}$/.test(t))return;let i=(n.label_skill??"").trim()||"document";if(!i.startsWith("escurel:"))return`markdown/instances/${i}/doc-${t.slice(0,12)}.md`}function ls(n){return n==="escurel"||n.startsWith("escurel:")||n.startsWith("escurel-")}function tr(n){return n.replace(/\.md$/i,"").replace(/[_-]+/g," ").replace(/\s+/g," ").trim().replace(/\b\w/g,r=>r.toUpperCase())}function cd(n){let r=n.frontmatter_excerpt;if(r&&typeof r=="object"){if(typeof r.title=="string"&&r.title.trim())return r.title.trim();if(typeof r.name=="string"&&r.name.trim())return r.name.trim()}return n.slug&&n.slug.trim()?tr(n.slug):tr(O(n.page_id)||Fe(n.page_id)||n.page_id)}var pd=new Set(["the","and","for","from","with","this","that","into","have","been","will","about","after","before","under","over","between","across","during","until","against","sent","draft","review","check","all","are","but","not","was","were","has","had","can","may","one","two","per","via","new","old","now","our","your","its","their","der","die","das","und","f\xFCr","mit","von","auf","aus","bei","nach","\xFCber","eine","einer","eines","einem","einen","dem","den","des","ist","sind","wurde","wird"]);function er(n){let r=new Set;for(let e of n.toLowerCase().split(/[^a-z0-9äöüß]+/i))e.length<3||pd.has(e)||/^20\d{2}$/.test(e)||/^q[1-4]$/.test(e)||r.add(e);return r}function ud(n,r,e){let t=n.frontmatter_excerpt??{},i=Array.isArray(t.tags)?t.tags.join(" "):typeof t.tags=="string"?t.tags:"",s=typeof t.summary=="string"?t.summary:"",a=typeof t.statement=="string"?t.statement:"",d=typeof t.id=="string"?t.id:"";return[r,n.slug??"",d,i,s,a,e].join(" ")}function cs(n,r){let e=0;for(let t of n)r.has(t)&&e++;return e}function hs(n,r,e){let i=[],s=new Set;for(let w of e?.wikilinkPages??[])!w.pageId||ls(w.skill)||s.has(w.pageId)||(s.add(w.pageId),i.push({pageId:w.pageId,title:w.title.trim()||tr(O(w.pageId)),skill:w.skill,snippet:"",reason:"Referenced in event",confidence:"high",source:"wikilink",score:10}));let a=new Map;for(let w of r){if(!w.page_id||w.page_kind==="skill"||ls(w.skill)||s.has(w.page_id))continue;let M=ft(w.snippet??""),R=a.get(w.page_id);if(!R)a.set(w.page_id,{hit:w,snippet:M});else{let F=w.score>R.hit.score?w:R.hit,H=w.score>R.hit.score?M||R.snippet:R.snippet||M;a.set(w.page_id,{hit:F,snippet:H})}}let d=[...a.values()].sort((w,M)=>M.hit.score-w.hit.score),l=e?.ingestDoc?.pageId,u=`${n.title??""} ${Qr(n)}`,h=er(u),g=er(n.title??""),v=[];for(let{hit:w,snippet:M}of d){let R=cd(w),F=typeof w.similarity=="number"?w.similarity:void 0,H=!!(l&&w.page_id===l),D=er(ud(w,R,M)),Ee=er(`${R} ${w.slug??""}`),P=cs(h,D),he=cs(g,Ee),ge=F!==void 0&&F>=.45;if(!H&&!ge&&P<2&&he<1)continue;let Ye=v.length===0&&i.length===0,Xe=F!==void 0&&F>=.55||P>=3||Ye&&(ge||he>=1||P>=2);v.push({pageId:w.page_id,title:R,skill:w.skill,snippet:M,reason:H?"Uploaded document":Ye&&Xe?"Best match":"Semantic match",confidence:H?"medium":Xe?"high":"medium",source:H?"ingest_doc":"semantic",score:w.score})}let m=e?.ingestDoc,b=!!(m&&v.some(w=>w.pageId===m.pageId)),y=!!(m&&!s.has(m.pageId)&&!b),C=Math.max(0,4-i.length-(y?1:0));for(let w of v){if(i.length>=4)break;s.has(w.pageId)||i.filter(M=>M.source==="semantic").length>=C&&w.source==="semantic"||(s.add(w.pageId),i.push(w))}return m&&!s.has(m.pageId)&&i.length<4&&(s.add(m.pageId),i.push({pageId:m.pageId,title:m.title.trim()||tr(O(m.pageId)),skill:m.skill||"document",snippet:"",reason:"Uploaded document",confidence:i.length===0?"medium":"low",source:"ingest_doc",score:.1})),i.slice(0,4)}function Xr(n){let r=n.provenance?.triage_for_event_id;return typeof r=="string"&&r.trim()?r.trim():void 0}function hd(n){let r=[],e=ft(n),t=e.length>240?`${e.slice(0,237).trimEnd()}\u2026`:e,i=/markdown\/instances\/[a-zA-Z0-9_-]+\/[a-zA-Z0-9._-]+\.md/g,s;for(;(s=i.exec(n))!==null;)r.push({pageId:s[0],rationale:t});for(let a of Yr(n))r.push({wikilink:a,rationale:t});return r}function gs(n,r,e){let t={helperEventId:n,...e.runId?{runId:e.runId}:{},mode:e.mode,...e.harness?{harness:e.harness}:{},status:"queued",steps:[],suggestedCandidates:[]},i=r.filter(d=>d.root_event_id===n||e.runId&&d.run_id===e.runId).slice().sort((d,l)=>(d.at??"").localeCompare(l.at??"")),s=new Set,a=d=>{for(let l of hd(d)){let u=l.pageId??l.wikilink??"";!u||s.has(u)||(s.add(u),t.suggestedCandidates.push(l))}};for(let d of i){!t.runId&&d.run_id&&(t.runId=d.run_id);let l;if(d.body&&d.body.trim().startsWith("{"))try{let u=JSON.parse(d.body);u&&typeof u=="object"&&(l=u)}catch{}if(d.title==="run-started")t.status==="queued"&&(t.status="running");else if(d.title==="run-progress"){t.status==="queued"&&(t.status="running");let u=l?.plan;if(Array.isArray(u)){let h=[];for(let g of u){let v=typeof g=="string"?g.trim():g&&typeof g=="object"&&typeof g.step=="string"?g.step.trim():"";v&&(h.push(v),a(v))}h.length&&(t.steps=h)}}else if(d.title==="run-finished"){let u=typeof l?.status=="string"?l.status.trim().toLowerCase():"",h=["failed","dead_letter","cancelled","error"].includes(u),g=v=>{if(!Array.isArray(v)||t.steps.length>0)return;let m=[];for(let b of v){let y=typeof b=="string"?b.trim():b&&typeof b=="object"&&typeof b.step=="string"?b.step.trim():"";y&&(m.push(y),a(y))}m.length&&(t.steps=m)};if(h){t.status="failed";let v=typeof l?.error=="string"&&l.error.trim()?l.error.trim():typeof l?.summary=="string"&&l.summary.trim()?l.summary.trim():"",m=typeof l?.reason=="string"&&l.reason.trim()?l.reason.trim():"";t.summary=v||(m&&m!=="permanent"?m:"Harness run failed. Open run to inspect the transcript.")}else if(t.status="completed",l){g(l.plan);let v=typeof l.summary=="string"&&l.summary.trim()?l.summary.trim():typeof l.note=="string"&&l.note.trim()?l.note.trim():void 0;v&&(t.summary=v,a(v))}else d.body?.trim()&&(t.summary=d.body.trim(),a(t.summary))}else if(d.title==="run-failed"){t.status="failed";let u=typeof l?.error=="string"&&l.error.trim()?l.error.trim():typeof l?.summary=="string"&&l.summary.trim()?l.summary.trim():d.body?.trim()||"Harness run failed.";t.summary=u}}return t}function fs(n,r){let e=r.skillId.trim();if(!e)throw new Error("A skill is required to ask a harness to triage this event.");let t=r.harness?.trim(),i=Qe(n,500),s=[`Triage unassigned inbox event \`${n.event_id}\`.`,n.title?`Title: ${n.title}`:"",`Original skill: ${n.label_skill||"unknown"}`,n.source?`Source: ${n.source}`:"",r.linkedDocPageId?`Linked uploaded document: \`${r.linkedDocPageId}\``:"",i?`Excerpt: ${i}`:"","","Search the knowledge base with `search` and `list_instances` to find the best matching target record.",r.mode==="plan"?"Report the top 1\u20133 candidate `markdown/instances/...md` page IDs and a one-line reason for each via `report_progress`. Do not modify or assign the event yet.":`Call \`assign_event\` with \`event_id: "${n.event_id}"\` and the best matching \`instance_page_id\` (or create a new record first if none exists).`].filter((a,d,l)=>a!==""||d>0&&l[d-1]!=="");return{label_skill:e,source:"workbench",mime:"text/plain",title:`Triage: ${n.title||n.event_id}`,body:s.join(`
`).trim(),provenance:{manual:{mode:r.mode,...t?{harness:t}:{}},triage_for_event_id:n.event_id}}}function ms(n,r){let e=Qe(n,500);return[`Please triage unassigned Escurel inbox event \`${n.event_id}\`.`,n.title?`- Title: ${n.title}`:"",`- Skill: ${n.label_skill||"unknown"}`,n.source?`- Source: ${n.source}`:"",r?`- Uploaded document: \`${r}\``:"",e?`- Excerpt: ${e}`:"","","Use `search` (and `list_instances` if needed) to find the best matching record, confirm it briefly, and assign it with `assign_event` (`event_id`, `instance_page_id`). If no suitable record exists, suggest creating one first."].filter((i,s,a)=>i!==""||s>0&&a[s-1]!=="").join(`
`).trim()}function gd(n){return n.toLowerCase().replace(/ä/g,"ae").replace(/ö/g,"oe").replace(/ü/g,"ue").replace(/ß/g,"ss").normalize("NFD").replace(/[\u0300-\u036f]/g,"").replace(/[^a-z0-9]+/g,"-").replace(/^-+|-+$/g,"").slice(0,64).replace(/-+$/g,"")||`record-${Date.now()}`}function Kr(n){return/^[a-zA-Z0-9._-]+$/.test(n)?n:JSON.stringify(n)}function vs(n,r){let e=r.title.trim()||r.event.title?.trim()||"Untitled record",t=gd(e),i=`markdown/instances/${n.id}/${t}.md`,s=new Set(n.required_frontmatter??[]),a=new Map((n.fields??[]).map(m=>[m.name,m])),d=r.fieldValues??{},l=["---","kind: instance",`id: ${Kr(t)}`,`skill: ${Kr(n.id)}`],u=new Set(["kind","id","skill"]),h=(m,b)=>{u.has(m)||!b.trim()||(u.add(m),l.push(`${m}: ${Kr(b.trim())}`))};s.has("name")||!s.has("title")&&a.has("name")&&!a.has("title")?h("name",d.name||e):h("title",d.title||e);for(let m of s){if(u.has(m))continue;let b=a.get(m),y=d[m]?.trim();if(y)h(m,y);else if(m==="at"||b?.kind==="date"||b?.kind==="datetime"){let C=(r.event.at??"").trim(),w=b?.kind==="date"?C?C.slice(0,10):new Date().toISOString().slice(0,10):C||new Date().toISOString();h(m,w)}else b?.kind==="enum"&&b.values&&b.values.length>0?h(m,b.values[0]):b?.kind==="bool"?h(m,"false"):(b?.kind==="int"||b?.kind==="float")&&h(m,"0")}for(let[m,b]of Object.entries(d))!u.has(m)&&b.trim()&&h(m,b);l.push("---");let g=["",`# ${e}`,""],v=(r.summary??"").trim()||Qe(r.event,500);if(v&&g.push(v,""),r.linkedDocPageId){let m=O(r.linkedDocPageId),b=r.linkedDocPageId.split("/")[2]||"document";m&&g.push(`Source document: [[${b}::${m}]]`,"")}return g.push(`Created from inbox event \`${r.event.event_id}\`.`,""),{pageId:i,content:l.join(`
`)+g.join(`
`)}}var fd=2500,bs=9e4,md=6,vd=2;function rr(n){return n==="escurel"||n.startsWith("escurel:")||n.startsWith("escurel-")}function bd(n){return!rr(n.id)&&n.backend?.kind==="markdown"&&n.capabilities?.writable===!0}function Ie(n,r,e){if(r){if(typeof r.title=="string"&&r.title.trim())return r.title.trim();if(typeof r.name=="string"&&r.name.trim())return r.name.trim()}return(e&&e.trim()||O(n)||Fe(n)||n).replace(/\.md$/i,"").replace(/[_-]+/g," ").replace(/\s+/g," ").trim().replace(/\b\w/g,i=>i.toUpperCase())}var _=class extends E{constructor(){super(...arguments);this.hideHeader=!1;this.inlinePreview=!1;this.pushActive=!1;this.tab="inbox";this.inbox={events:[],hasMore:!1};this.queueFilter="all";this.log={events:[],hasMore:!1};this.logLabelFilter="escurel:run";this.logLabel="";this.skills=[];this.runtimes=[];this.loading=!1;this.errorMessage="";this.statusMessage="";this.candidatesByEvent={};this.candidatesLoadingByEvent={};this.ingestDocByEvent={};this.resolvedTitlesByPage={};this.assignDrafts={};this.canDismiss=!1;this.assistExpandedByEvent={};this.assistMode="search";this.spotlightQuery="";this.spotlightSkill="";this.spotlightResults=[];this.spotlightLoading=!1;this.spotlightTouched=!1;this.harnessChoice="";this.harnessMode="plan";this.harnessTriageByEvent={};this.createSkillId="";this.createTitle="";this.createNotes="";this.createFields={};this.creating=!1;this.previewOpen=!1;this.previewLoading=!1;this.previewError="";this.captureOpen=!1;this.captureSkill="";this.capturePageId="";this.captureTitle="";this.captureBody="";this.captureMode="run";this.captureHarness="";this.capturing=!1;this.triggeringEventKey="";this.triggeredRunByEvent={};this.candidateReqSeq=new Map;this.spotlightReqSeq=0;this.harnessPollStartedAt=new Map;this.isConnectedLive=!1;this.pendingPushRefresh=!1;this.onWindowKeydown=e=>{e.key==="Escape"&&this.previewOpen&&(this.previewOpen=!1)}}static{this.styles=[B,Te,se,A`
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

      .runner-pill {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        padding: 3px 9px;
        border-radius: 999px;
        font-size: 0.82em;
        border: 1px solid var(--escurel-border);
      }

      .runner-pill.online {
        color: var(--vscode-charts-green, #0b6b63);
        background: color-mix(in srgb, currentColor 11%, transparent);
        border-color: color-mix(in srgb, currentColor 30%, transparent);
      }

      .runner-pill.offline {
        color: var(--vscode-charts-orange, var(--vscode-editorWarning-foreground, #b45309));
        background: color-mix(in srgb, currentColor 11%, transparent);
        border-color: color-mix(in srgb, currentColor 30%, transparent);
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

      .capture-drawer {
        padding: 12px 14px;
        border-bottom: 1px solid var(--escurel-border);
        background: var(--vscode-sideBar-background, #f8fafc);
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
        gap: 10px;
      }

      .capture-drawer .full-row {
        grid-column: 1 / -1;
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
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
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
    `]}connectedCallback(){super.connectedCallback(),this.isConnectedLive=!0,window.addEventListener("keydown",this.onWindowKeydown)}disconnectedCallback(){this.isConnectedLive=!1,window.removeEventListener("keydown",this.onWindowKeydown),this.spotlightTimer&&(clearTimeout(this.spotlightTimer),this.spotlightTimer=void 0),this.harnessPollTimer&&(clearInterval(this.harnessPollTimer),this.harnessPollTimer=void 0),this.copiedTimer&&(clearTimeout(this.copiedTimer),this.copiedTimer=void 0),super.disconnectedCallback()}updated(e){e.has("pushActive")&&(this.pushActive?this.stopHarnessPolling():this.hasActiveHarnessTriage()&&this.startHarnessPolling()),e.has("transport")&&this.transport&&this.transport!==this.lastTransport&&(this.lastTransport=this.transport,queueMicrotask(()=>void this.refresh())),e.has("initialEventId")&&this.initialEventId&&this.selectEventById(this.initialEventId)}notifyPushEvent(e){if(!this.transport)return;let t=e?.label_skill??"";if(t==="escurel:run"||t==="escurel:triage-helper"){this.hasActiveHarnessTriage()&&this.pollHarnessStates(),this.tab==="log"&&this.loadEventLog(!1);return}if(this.loading){this.pendingPushRefresh=!0;return}this.refresh()}selectEventById(e){let t=e.trim();t&&(this.tab="inbox",this.initialEventId=t,this.queueFilter="all",this.visibleInboxEvents.some(i=>i.event_id===t)?this.selectEvent(t):this.selectedEventId=t)}reportError(e){this.errorMessage=e}get visibleInboxEvents(){return this.inbox.events.filter(e=>!Xr(e))}get filteredQueueEvents(){let e=this.visibleInboxEvents;return this.queueFilter==="unassigned"?e.filter(t=>!t.instance_page_id):this.queueFilter==="assigned"?e.filter(t=>!!t.instance_page_id):e}get selectedEvent(){let e=this.filteredQueueEvents;if(e.length){if(this.selectedEventId){let t=e.find(i=>i.event_id===this.selectedEventId);if(t)return t}return e[0]}}get userSkills(){return this.skills.filter(e=>!rr(e.id))}get writableSkills(){return this.skills.filter(bd)}async refresh(){if(this.transport){this.loading=!0,this.errorMessage="",this.candidatesByEvent={},this.ingestDocByEvent={};try{let[e,t,i]=await Promise.all([this.transport.listRuntimes?this.transport.listRuntimes().catch(()=>({runtimes:[]})):Promise.resolve({runtimes:[]}),this.transport.listSkills?this.transport.listSkills().catch(()=>[]):Promise.resolve([]),this.transport.listTools?this.transport.listTools().catch(()=>[]):Promise.resolve([]),this.loadInbox(!1),this.tab==="log"?this.loadEventLog(!1):Promise.resolve()]);this.runtimes=e.runtimes??[],this.skills=t??[],this.canDismiss=i.includes("dismiss_event"),this.syncSelection(),this.syncHarnessStatesFromInbox();let s=this.selectedEvent;s&&(this.syncCreateFormForEvent(s),s.instance_page_id?this.ensureTitleForPage(s.instance_page_id):this.ensureCandidates(s)),this.prefetchCandidates()}catch(e){this.errorMessage=e instanceof Error?e.message:String(e)}finally{this.loading=!1,this.pendingPushRefresh&&(this.pendingPushRefresh=!1,queueMicrotask(()=>void this.refresh()))}}}syncSelection(){let e=this.visibleInboxEvents;if(this.initialEventId&&e.some(i=>i.event_id===this.initialEventId)){this.selectedEventId=this.initialEventId;return}if(this.selectedEventId&&e.some(i=>i.event_id===this.selectedEventId))return;let t=e.find(i=>!i.instance_page_id);this.selectedEventId=t?.event_id??e[0]?.event_id}syncHarnessStatesFromInbox(){let e=!1,t={...this.harnessTriageByEvent};for(let i of this.inbox.events){let s=Xr(i);if(s){if(!t[s]){let a=i.provenance?.manual;t[s]={helperEventId:i.event_id,...i.run_id?{runId:i.run_id}:{},mode:a?.mode==="run"?"run":"plan",...a?.harness?{harness:a.harness}:{},status:i.status==="processed"?"completed":"queued",steps:[],suggestedCandidates:[]}}(t[s].status==="queued"||t[s].status==="running")&&(e=!0,this.harnessPollStartedAt.has(s)||this.harnessPollStartedAt.set(s,Date.now()))}}this.harnessTriageByEvent=t,e&&(this.startHarnessPolling(),this.pollHarnessStates())}async loadRows(e,t,i){let s=await i(t?e.cursor:void 0),a=new Map((t?e.events:[]).map(l=>[l.event_id,l])),d=l=>(l.events??[]).forEach(u=>a.set(u.event_id,u));for(d(s);!t&&a.size<e.events.length&&s.has_more&&s.next_cursor;)s=await i(s.next_cursor),d(s);return{events:[...a.values()],...s.next_cursor?{cursor:s.next_cursor}:{},hasMore:!!(s.has_more&&s.next_cursor)}}emitCountsChanged(){this.dispatchEvent(new CustomEvent("escurel-counts-changed",{detail:{inbox:this.visibleInboxEvents.length},bubbles:!0,composed:!0}))}async loadInbox(e){if(!this.transport?.listInbox)return;let t=e?this.diagnostics:void 0;this.inbox=await this.loadRows(this.inbox,e,async i=>{let s=await this.transport.listInbox({include_diagnostics:!0,limit:50,...i?{cursor:i}:{}});return s.diagnostics&&(t={...s.diagnostics,events:{...t?.events,...s.diagnostics.events}}),s}),this.diagnostics=t,this.emitCountsChanged()}async loadEventLog(e){if(!this.transport?.listEvents)return;let t=this.logLabelFilter.trim()||"escurel:run",i=t===this.logLabel?this.log:{events:[],hasMore:!1},s=await this.loadRows(i,e,a=>this.transport.listEvents({label_skill:t,newest_first:!0,include_system:!0,limit:50,...a?{cursor:a}:{}}));this.logLabel=t,this.log=s}async ensureTitleForPage(e){if(!(!e||this.resolvedTitlesByPage[e]||!this.transport?.expand))try{let t=await this.transport.expand(e),i=Ie(e,t.frontmatter,t.page?.slug);this.resolvedTitlesByPage={...this.resolvedTitlesByPage,[e]:{title:i,skill:t.page?.skill??e.split("/")[2]??""}}}catch{}}async findCandidatesForEvent(e){let t=this.transport;if(!t)return[];let i=[],s=Yr(`${e.title??""}
${e.body??""}`).slice(0,4);if(s.length&&t.resolve){let v=await Promise.all(s.map(async m=>{try{let b=await t.resolve(`[[${m}]]`);return!b.exists||!b.page?.page_id?null:{pageId:b.page.page_id,title:Ie(b.page.page_id,void 0,b.page.slug),skill:b.page.skill}}catch{return null}}));for(let m of v)m&&i.push(m)}let a,d=us(e);if(d){let v,m=e.label_skill||"document";if(t.expand)try{let b=await t.expand(d);v=Ie(d,b.frontmatter,b.page?.slug),m=b.page?.skill??m}catch{}v&&(a={pageId:d,title:v,skill:m},this.ingestDocByEvent={...this.ingestDocByEvent,[e.event_id]:a},this.resolvedTitlesByPage={...this.resolvedTitlesByPage,[d]:{title:v,skill:m}})}let l=[],u=ps(e);if(u&&t.search)try{l=(await t.search(u,{k:8,page_kind:"instance"}))?.hits??[]}catch{l=[]}let h=hs(e,l,{wikilinkPages:i,...a?{ingestDoc:a}:{}}),g={};for(let v of h)this.resolvedTitlesByPage[v.pageId]||(g[v.pageId]={title:v.title,skill:v.skill});return Object.keys(g).length&&(this.resolvedTitlesByPage={...this.resolvedTitlesByPage,...g}),h}async ensureCandidates(e){if(!this.transport||e.instance_page_id||this.candidatesByEvent[e.event_id]!==void 0||this.candidatesLoadingByEvent[e.event_id])return;let t=(this.candidateReqSeq.get(e.event_id)??0)+1;this.candidateReqSeq.set(e.event_id,t),this.candidatesLoadingByEvent={...this.candidatesLoadingByEvent,[e.event_id]:!0};try{let i=await this.findCandidatesForEvent(e);if(this.candidateReqSeq.get(e.event_id)!==t)return;this.candidatesByEvent={...this.candidatesByEvent,[e.event_id]:i}}finally{this.candidateReqSeq.get(e.event_id)===t&&(this.candidatesLoadingByEvent={...this.candidatesLoadingByEvent,[e.event_id]:!1})}}async prefetchCandidates(){let e=this.visibleInboxEvents.filter(s=>!s.instance_page_id&&this.candidatesByEvent[s.event_id]===void 0).slice(0,md),t=0,i=async()=>{for(;this.isConnectedLive&&t<e.length;){let s=e[t++];await this.ensureCandidates(s)}};await Promise.all(Array.from({length:Math.min(vd,e.length)},()=>i()))}selectEvent(e){if(this.selectedEventId===e)return;this.selectedEventId=e,this.confirmDismissId=void 0,this.spotlightQuery="",this.spotlightSkill="",this.spotlightResults=[],this.spotlightTouched=!1,this.copiedForEvent=void 0;let t=this.visibleInboxEvents.find(i=>i.event_id===e);t&&(this.syncCreateFormForEvent(t),t.instance_page_id?this.ensureTitleForPage(t.instance_page_id):this.ensureCandidates(t))}onQueueKey(e){if(e.key!=="ArrowDown"&&e.key!=="ArrowUp")return;let t=this.filteredQueueEvents;if(!t.length)return;let i=Math.max(0,t.findIndex(d=>d.event_id===this.selectedEvent?.event_id)),s=e.key==="ArrowDown"?Math.min(t.length-1,i+1):Math.max(0,i-1),a=t[s];a&&(e.preventDefault(),this.selectEvent(a.event_id),this.updateComplete.then(()=>{this.renderRoot.querySelector(`.inbox-row[data-event-id="${CSS.escape(a.event_id)}"]`)?.focus()}))}syncCreateFormForEvent(e){if(this.createInitEventId===e.event_id)return;this.createInitEventId=e.event_id;let t=this.writableSkills,i=t.find(a=>a.id===e.label_skill)??t.find(a=>a.id==="note")??t[0];this.createSkillId=i?.id??"",this.createTitle=e.title?.trim()??"",this.createNotes=Qe(e,400);let s={};for(let a of i?.fields??[])a.required&&a.kind==="enum"&&a.values?.length&&(s[a.name]=a.values[0]);this.createFields=s}onCreateSkillChange(e){this.createSkillId=e;let t=this.writableSkills.find(s=>s.id===e),i={};for(let s of t?.fields??[])s.required&&s.kind==="enum"&&s.values?.length&&(i[s.name]=this.createFields[s.name]||s.values[0]);this.createFields=i}scheduleSpotlightSearch(){if(this.spotlightTimer&&clearTimeout(this.spotlightTimer),this.spotlightTouched=!0,!this.spotlightQuery.trim()&&!this.spotlightSkill){this.spotlightResults=[],this.spotlightLoading=!1;return}this.spotlightTimer=setTimeout(()=>{this.runSpotlightSearch()},200)}async runSpotlightSearch(){if(!this.transport)return;let e=++this.spotlightReqSeq,t=this.spotlightQuery.trim(),i=this.spotlightSkill;this.spotlightLoading=!0;try{let s=[];if(t&&this.transport.search?s=((await this.transport.search(t,{k:10,page_kind:"instance",...i?{skill:i}:{}}))?.hits??[]).filter(d=>d.page_kind!=="skill"&&!rr(d.skill)).reduce((d,l)=>(d.some(u=>u.pageId===l.page_id)||d.push({pageId:l.page_id,title:Ie(l.page_id,l.frontmatter_excerpt,l.slug),skill:l.skill,snippet:(l.snippet??"").replace(/\s+/g," ").trim()}),d),[]):i&&this.transport.listInstances&&(s=((await this.transport.listInstances(i))?.instances??[]).slice(0,20).map(d=>({pageId:d.page_id,title:Ie(d.page_id,d.frontmatter),skill:d.skill||i,snippet:typeof d.frontmatter?.summary=="string"?d.frontmatter.summary.trim():""}))),e!==this.spotlightReqSeq)return;this.spotlightResults=s}catch{if(e!==this.spotlightReqSeq)return;this.spotlightResults=[]}finally{e===this.spotlightReqSeq&&(this.spotlightLoading=!1)}}async guard(e){this.errorMessage="";try{await e()}catch(t){this.errorMessage=X(t)}}async switchTab(e){this.tab=e,e==="log"&&await this.guard(()=>this.loadEventLog(!1))}onTabKey(e){let t=this.tab==="inbox"?"log":"inbox",i={ArrowRight:t,ArrowLeft:t,Home:"inbox",End:"log"}[e.key];i&&(e.preventDefault(),this.switchTab(i),this.updateComplete.then(()=>this.renderRoot.querySelector(`#tab-${i}`)?.focus()))}async assignTarget(e,t,i){let s=t.trim();if(!s){this.errorMessage="Choose a record before assigning.";return}if(!this.transport?.assignEvent){this.errorMessage="This transport does not support assign_event.";return}this.assigningId=e,this.errorMessage="";try{await this.transport.assignEvent(e,s);let a=this.harnessTriageByEvent[e];a?.helperEventId&&this.transport.assignEvent(a.helperEventId,s).catch(()=>{}),this.lastCaptured=void 0;let d=i||this.resolveTargetLabel(s);this.statusMessage=`Assigned to ${d}.`,this.statusOpenPageId=s,this.assignDrafts={...this.assignDrafts,[e]:""},await this.loadInbox(!1);let l=this.visibleInboxEvents.find(u=>!u.instance_page_id&&u.event_id!==e);this.selectedEventId=l?.event_id??this.visibleInboxEvents[0]?.event_id,l&&(this.syncCreateFormForEvent(l),this.ensureCandidates(l))}catch(a){this.errorMessage=a instanceof Error?a.message:String(a)}finally{this.assigningId=void 0}}async dismissInboxEvent(e){if(!this.transport?.dismissEvent){this.errorMessage="This transport does not support dismiss_event.";return}this.dismissingId=e.event_id,this.errorMessage="";try{await this.transport.dismissEvent(e.event_id);let t=this.harnessTriageByEvent[e.event_id];t?.helperEventId&&this.transport.dismissEvent(t.helperEventId).catch(()=>{}),this.confirmDismissId=void 0,this.statusMessage=`Dismissed "${e.title||e.event_id}".`,this.statusOpenPageId=void 0,this.lastCaptured=void 0,await this.loadInbox(!1);let i=this.visibleInboxEvents.find(s=>!s.instance_page_id&&s.event_id!==e.event_id);this.selectedEventId=i?.event_id??this.visibleInboxEvents[0]?.event_id,i&&(this.syncCreateFormForEvent(i),this.ensureCandidates(i))}catch(t){this.errorMessage=t instanceof Error?t.message:String(t),this.confirmDismissId=void 0}finally{this.dismissingId=void 0}}async createAndAssign(e){if(!this.transport?.updatePage||!this.transport?.assignEvent){this.errorMessage="This transport does not support creating and assigning records.";return}let t=this.writableSkills.find(s=>s.id===this.createSkillId);if(!t){this.errorMessage="Choose a writable skill first.";return}let i=this.createTitle.trim();if(!i){this.errorMessage="Enter a title for the new record.";return}this.creating=!0,this.errorMessage="";try{let s=this.ingestDocByEvent[e.event_id]?.pageId,a=vs(t,{title:i,summary:this.createNotes,fieldValues:this.createFields,event:e,...s?{linkedDocPageId:s}:{}});await this.transport.updatePage(a.pageId,a.content,""),this.resolvedTitlesByPage={...this.resolvedTitlesByPage,[a.pageId]:{title:i,skill:t.id}},this.candidatesByEvent={},await this.assignTarget(e.event_id,a.pageId,i)}catch(s){this.errorMessage=s instanceof Error?s.message:String(s)}finally{this.creating=!1}}async askHarnessToTriage(e){if(!this.transport?.captureEvent){this.errorMessage="This transport does not support capture_event.";return}let t=this.skills.find(i=>i.id===e.label_skill&&!rr(i.id))?.id||this.userSkills[0]?.id||e.label_skill;if(!t){this.errorMessage="No skill available to run a triage harness.";return}this.harnessStartingFor=e.event_id,this.errorMessage="";try{let i=this.ingestDocByEvent[e.event_id]?.pageId,s=fs(e,{skillId:t,mode:this.harnessMode,...this.harnessChoice?{harness:this.harnessChoice}:{},...i?{linkedDocPageId:i}:{}}),a=await this.transport.captureEvent(s),d={helperEventId:a.event_id,...a.run_id?{runId:a.run_id}:{},mode:this.harnessMode,...this.harnessChoice?{harness:this.harnessChoice}:{},status:"queued",steps:[],suggestedCandidates:[]};this.harnessTriageByEvent={...this.harnessTriageByEvent,[e.event_id]:d},this.harnessPollStartedAt.set(e.event_id,Date.now()),this.startHarnessPolling(),this.pollHarnessStates(),this.dispatchEvent(new CustomEvent("escurel-run-triggered",{bubbles:!0,composed:!0,detail:{source:"inbox-triage",eventId:a.event_id,runId:a.run_id}}))}catch(i){this.errorMessage=i instanceof Error?i.message:String(i)}finally{this.harnessStartingFor=void 0}}stopHarnessPolling(){this.harnessPollTimer&&(clearInterval(this.harnessPollTimer),this.harnessPollTimer=void 0)}hasActiveHarnessTriage(){return Object.values(this.harnessTriageByEvent).some(e=>e.status==="queued"||e.status==="running")}startHarnessPolling(){if(this.pushActive){this.stopHarnessPolling();return}this.harnessPollTimer||!this.isConnectedLive||(this.harnessPollTimer=setInterval(()=>{if(this.pushActive){this.stopHarnessPolling();return}this.pollHarnessStates()},fd))}async pollHarnessStates(){if(!this.transport?.listEvents||!this.isConnectedLive)return;let e=Object.entries(this.harnessTriageByEvent).filter(([,d])=>d.status==="queued"||d.status==="running");if(!e.length){this.harnessPollTimer&&(clearInterval(this.harnessPollTimer),this.harnessPollTimer=void 0);return}let t=Date.now(),i={...this.harnessTriageByEvent},s=!1;for(let[d,l]of e){let u=this.harnessPollStartedAt.get(d)??t;if(!(t-u>bs))try{let h=await this.transport.listEvents({root_event_id:l.helperEventId,include_system:!0,limit:50}),g=gs(l.helperEventId,h.events??[],{mode:l.mode,...l.harness?{harness:l.harness}:{},...l.runId?{runId:l.runId}:{}});for(let v of g.suggestedCandidates)if(!v.pageId&&v.wikilink&&this.transport.resolve)try{let m=await this.transport.resolve(`[[${v.wikilink}]]`);m.exists&&m.page?.page_id&&(v.pageId=m.page.page_id,this.resolvedTitlesByPage={...this.resolvedTitlesByPage,[m.page.page_id]:{title:Ie(m.page.page_id,void 0,m.page.slug),skill:m.page.skill}})}catch{}i[d]=g,s=!0}catch{}}s&&(this.harnessTriageByEvent=i),!Object.values(i).some(d=>(d.status==="queued"||d.status==="running")&&t-(this.harnessPollStartedAt.get(d.helperEventId)??t)<=bs)&&this.harnessPollTimer&&(clearInterval(this.harnessPollTimer),this.harnessPollTimer=void 0)}async copyTriagePrompt(e){let t=this.ingestDocByEvent[e.event_id]?.pageId,i=ms(e,t);try{await navigator.clipboard.writeText(i)}catch{}this.copiedForEvent=e.event_id,this.copiedTimer&&clearTimeout(this.copiedTimer),this.copiedTimer=setTimeout(()=>{this.copiedForEvent===e.event_id&&(this.copiedForEvent=void 0)},2500)}async submitCapture(){if(!this.transport?.captureEvent){this.errorMessage="This transport does not support capture_event.";return}let e=this.captureSkill.trim();if(!e){this.errorMessage="A label_skill is required to capture an event.";return}this.capturing=!0,this.errorMessage="";try{let t=_t({skill:e,...this.capturePageId.trim()?{pageId:this.capturePageId.trim()}:{},mode:this.captureMode,...this.captureHarness.trim()?{harness:this.captureHarness.trim()}:{},...this.captureTitle.trim()?{title:this.captureTitle.trim()}:{},...this.captureBody.trim()?{body:this.captureBody.trim()}:{}}),i=await this.transport.captureEvent(t);this.lastCaptured={eventId:i.event_id,...i.run_id?{runId:i.run_id}:{}},this.statusMessage=`Captured event ${i.event_id}.`,this.statusOpenPageId=void 0,this.captureTitle="",this.captureBody="",this.dispatchEvent(new CustomEvent("escurel-run-triggered",{bubbles:!0,composed:!0,detail:{source:"inbox-capture",eventId:i.event_id,runId:i.run_id}})),await this.loadInbox(!1)}catch(t){this.errorMessage=t instanceof Error?t.message:String(t)}finally{this.capturing=!1}}emitOpenPage(e){if(this.inlinePreview&&this.transport?.expand){this.openInlinePreview(e);return}this.dispatchEvent(new CustomEvent("escurel-open-page",{detail:{pageId:e},bubbles:!0,composed:!0}))}async openInlinePreview(e){if(this.transport?.expand){this.previewOpen=!0,this.previewLoading=!0,this.previewError="",this.previewPage={pageId:e,title:this.resolveTargetLabel(e),skill:e.split("/")[2]||"record",body:""};try{let t=await this.transport.expand(e),i=t.frontmatter??{},s=Ie(e,i,t.page?.slug),a=t.page?.skill??(e.split("/")[2]||"record"),d=typeof i.summary=="string"&&i.summary.trim()?i.summary.trim():void 0,l=(t.body??"").replace(/^---\r?\n[\s\S]*?\r?\n---\r?\n?/,"").trim();this.previewPage={pageId:e,title:s,skill:a,...d?{summary:d}:{},body:l}}catch(t){this.previewError=t instanceof Error?t.message:String(t)}finally{this.previewLoading=!1}}}renderInlinePreview(){if(!this.previewOpen)return c;let e=this.previewPage,t=this.selectedEvent,i=!!(t&&!t.instance_page_id&&e?.pageId&&!this.previewLoading&&!this.previewError);return o`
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
    `}emitOpenRun(e){this.dispatchEvent(new CustomEvent("escurel-open-run",{detail:e,bubbles:!0,composed:!0}))}emitStartRunner(){this.dispatchEvent(new CustomEvent("escurel-start-runner",{bubbles:!0,composed:!0}))}diagTone(e){return e==="eligible"||e==="ready"||e==="processed"?"ok":e==="claimed"?"accent":e==="incomplete"||e==="unavailable"||e==="awaiting_assignment"||e==="queued"?"warn":e==="requirements_unmet"||e==="rejected"||e==="error"||e==="dead_letter"?"bad":"accent"}humanizeSkillLabel(e){return e.replace(/[_-]+/g," ").replace(/\b\w/g,t=>t.toUpperCase())}async triggerAssignedEvent(e,t){if(!this.transport?.captureEvent){this.errorMessage="This transport does not support triggering runs.";return}let i=(e.label_skill??"").trim();if(!i||i.startsWith("escurel:")){this.errorMessage="This event does not have a runnable skill.";return}let s=`${e.event_id}:${t}`;if(!this.triggeringEventKey){this.triggeringEventKey=s,this.errorMessage="";try{let d=ie(this.runtimes).harnesses[0]?.name,l=await this.transport.captureEvent({label_skill:i,...e.instance_page_id?{instance_page_id:e.instance_page_id}:{},source:"workbench",mime:"text/plain",title:e.title?.trim()||`${this.humanizeSkillLabel(i)}`,body:e.body?.trim()||`Triggered from inbox event ${e.event_id}.`,provenance:{manual:{mode:t,...d?{harness:d}:{}},triggered_from_event_id:e.event_id}});this.triggeredRunByEvent={...this.triggeredRunByEvent,[e.event_id]:{eventId:l.event_id,...l.run_id?{runId:l.run_id}:{},mode:t}},this.lastCaptured={eventId:l.event_id,...l.run_id?{runId:l.run_id}:{}},this.statusMessage=`${t==="plan"?"Plan":"Run"} queued (${l.event_id}).`,this.dispatchEvent(new CustomEvent("escurel-run-triggered",{bubbles:!0,composed:!0,detail:{source:"inbox-assigned",eventId:l.event_id,runId:l.run_id}})),this.statusOpenPageId=e.instance_page_id??void 0,this.dispatchEvent(new CustomEvent("escurel-counts-changed",{detail:{},bubbles:!0,composed:!0})),await this.loadInbox(!1)}catch(a){this.errorMessage=a instanceof Error?a.message:String(a)}finally{this.triggeringEventKey=""}}}humanizeStatus(e,t,i){let s=t?.state??"";return e.status==="processed"||s==="processed"?{label:"Processed",tone:"ok"}:s==="claimed"?{label:"Agent working",tone:"accent",hint:"Agent working on this now\u2026"}:s==="recovering"?{label:"Recovering",tone:"warn",hint:t?.reason||"Server recently restarted; waiting for the claim recovery window before picking up pre-restart events."}:s==="dead_letter"||s==="error"||s==="rejected"?{label:"Failed",tone:"bad",...t?.reason?{hint:t.reason}:{}}:!e.instance_page_id&&!e.run_id?i?.hasSuggestedCandidate?{label:"Match suggested",tone:"teal"}:{label:"Needs assignment",tone:"warn"}:s==="eligible"||s==="ready"?{label:"Ready",tone:"ok"}:s==="incomplete"?{label:"Incomplete",tone:"warn",hint:"Waiting for an eligible runner."}:s==="requirements_unmet"||s==="unavailable"?{label:"Paused",tone:"warn",hint:"Paused \u2014 start the local runner to process this item."}:{label:e.status==="inbox"?"Waiting":e.status,tone:this.diagTone(s||e.status)}}resolveTargetLabel(e){let t=this.resolvedTitlesByPage[e];return t?t.title:Ie(e)}renderCaptureDrawer(){if(!this.captureOpen)return c;let e=ie(this.runtimes);return o`
      <section class="capture-drawer" aria-label="Capture event or quick trigger">
        <div class="field">
          <label for="capture-skill">Skill (label_skill)</label>
          <input
            id="capture-skill"
            name="capture-skill"
            type="text"
            placeholder="vendor"
            .value=${this.captureSkill}
            @input=${t=>{this.captureSkill=t.target.value}}
          />
        </div>
        <div class="field">
          <label for="capture-page">Target page (optional)</label>
          <input
            id="capture-page"
            name="capture-page"
            type="text"
            placeholder="instances/vendor/nordic-freight"
            .value=${this.capturePageId}
            @input=${t=>{this.capturePageId=t.target.value}}
          />
        </div>
        <div class="field">
          <label for="capture-mode">Mode</label>
          <select
            id="capture-mode"
            name="capture-mode"
            .value=${this.captureMode}
            @change=${t=>{this.captureMode=t.target.value}}
          >
            <option value="run">Run now</option>
            <option value="plan">Plan first</option>
          </select>
        </div>
        <div class="field">
          <label for="capture-harness">Harness</label>
          <select
            id="capture-harness"
            name="capture-harness"
            .value=${this.captureHarness}
            @change=${t=>{this.captureHarness=t.target.value}}
          >
            <option value="">Auto</option>
            ${e.harnesses.map(t=>o`<option value=${t.name}>${t.name}</option>`)}
          </select>
        </div>
        <div class="field full-row">
          <label for="capture-title">Title (optional)</label>
          <input
            id="capture-title"
            name="capture-title"
            type="text"
            placeholder="Manual SLA check"
            .value=${this.captureTitle}
            @input=${t=>{this.captureTitle=t.target.value}}
          />
        </div>
        <div class="field full-row">
          <label for="capture-body">Body (optional)</label>
          <textarea
            id="capture-body"
            name="capture-body"
            placeholder="Started from the workbench."
            .value=${this.captureBody}
            @input=${t=>{this.captureBody=t.target.value}}
          ></textarea>
        </div>
        <div class="drawer-actions full-row">
          <button
            type="button"
            class="primary"
            data-action="submit-capture"
            ?disabled=${this.capturing}
            @click=${()=>void this.submitCapture()}
          >
            ${this.capturing?o`<span class="escurel-spinner" aria-hidden="true"></span>Capturing…`:"Capture & Trigger"}
          </button>
          <button
            type="button"
            @click=${()=>{this.captureOpen=!1}}
          >
            Cancel
          </button>
        </div>
      </section>
    `}async openWikilink(e){if(this.transport?.resolve)try{let i=(await this.transport.resolve(e))?.page?.page_id;if(i){this.emitOpenPage(i);return}}catch{}this.dispatchEvent(new CustomEvent("escurel-wikilink",{detail:e,bubbles:!0,composed:!0}))}renderHarnessCard(e){let t=this.harnessTriageByEvent[e.event_id];if(!t)return c;let i=t.status==="queued"||t.status==="running",s=t.status==="failed",a=s&&/not logged in|\/login/i.test(t.summary??"");return o`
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
                ${Q(t.summary)}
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
    `}renderAssignmentAssistant(e,t){let i=ie(this.runtimes),s=i.onlineCount>0,a=this.assistExpandedByEvent[e.event_id]??!t,d=this.spotlightQuery.trim(),l=d.startsWith("markdown/")||d.startsWith("instances/");if(!a)return o`
        <button
          type="button"
          class="assist-toggle"
          data-action="toggle-assist"
          @click=${()=>{this.assistExpandedByEvent={...this.assistExpandedByEvent,[e.event_id]:!0}}}
        >
          Find another record, ask a harness, or create new
        </button>
      `;let h=(this.writableSkills.find(g=>g.id===this.createSkillId)?.fields??[]).filter(g=>g.required&&g.name!=="title"&&g.name!=="name"&&g.name!=="at");return o`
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
                @input=${g=>{this.spotlightQuery=g.target.value,this.scheduleSpotlightSearch()}}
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
                    ${this.userSkills.slice(0,8).map(g=>o`
                        <button
                          type="button"
                          class="filter-chip"
                          data-skill-filter=${g.id}
                          aria-pressed=${this.spotlightSkill===g.id?"true":"false"}
                          @click=${()=>{this.spotlightSkill=g.id,this.spotlightTouched=!0,this.runSpotlightSearch()}}
                        >
                          ${g.title||this.humanizeSkillLabel(g.id)}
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
                      ${this.spotlightResults.map(g=>o`
                          <div class="match-row" data-search-hit=${g.pageId}>
                            <div class="match-row-main">
                              <div class="match-row-title">
                                <span class="match-row-name" title=${g.title}>${g.title}</span>
                                <span class="skill-pill">${this.humanizeSkillLabel(g.skill)}</span>
                              </div>
                              ${g.snippet?o`<span class="match-row-snippet">${g.snippet}</span>`:c}
                            </div>
                            <div class="match-row-actions">
                              <button
                                type="button"
                                class="ghost"
                                @click=${()=>this.emitOpenPage(g.pageId)}
                              >
                                Preview
                              </button>
                              <button
                                type="button"
                                data-assign-search-btn=${g.pageId}
                                ?disabled=${this.assigningId===e.event_id}
                                @click=${()=>void this.assignTarget(e.event_id,g.pageId,g.title)}
                              >
                                Assign
                              </button>
                            </div>
                          </div>
                        `)}
                    </div>`:this.spotlightTouched?o`<p class="helper-note">No matching records found. Try another term, pick a skill above, or switch to Create New.</p>`:o`<p class="helper-note">Type a topic or click a skill pill to browse existing records.</p>`}
            `:c}

        ${this.assistMode==="harness"?s?o`
                <p class="helper-note">
                  Ask a local runner harness to search your knowledge base and recommend or assign the best record.
                </p>
                <div class="field">
                  <label>Harness</label>
                  <div class="pill-row">
                    <button
                      type="button"
                      class="filter-chip"
                      aria-pressed=${this.harnessChoice===""?"true":"false"}
                      @click=${()=>{this.harnessChoice=""}}
                    >
                      Auto
                    </button>
                    ${i.harnesses.map(g=>o`
                        <button
                          type="button"
                          class="filter-chip"
                          aria-pressed=${this.harnessChoice===g.name?"true":"false"}
                          @click=${()=>{this.harnessChoice=g.name}}
                        >
                          ${g.name}
                        </button>
                      `)}
                  </div>
                </div>
                <div class="field">
                  <label>Mode</label>
                  <div class="pill-row">
                    <button
                      type="button"
                      class="filter-chip"
                      aria-pressed=${this.harnessMode==="plan"?"true":"false"}
                      @click=${()=>{this.harnessMode="plan"}}
                    >
                      Suggest first (Plan)
                    </button>
                    <button
                      type="button"
                      class="filter-chip"
                      aria-pressed=${this.harnessMode==="run"?"true":"false"}
                      @click=${()=>{this.harnessMode="run"}}
                    >
                      Auto-assign (Run)
                    </button>
                  </div>
                </div>
                <div class="drawer-actions">
                  <button
                    type="button"
                    class="primary"
                    data-ask-harness-btn=${e.event_id}
                    ?disabled=${this.harnessStartingFor===e.event_id}
                    @click=${()=>void this.askHarnessToTriage(e)}
                  >
                    ${this.harnessStartingFor===e.event_id?o`<span class="escurel-spinner" aria-hidden="true"></span>Starting harness…`:"Ask Harness to Triage"}
                  </button>
                  <button
                    type="button"
                    data-copy-prompt-btn=${e.event_id}
                    @click=${()=>void this.copyTriagePrompt(e)}
                  >
                    ${this.copiedForEvent===e.event_id?"Copied":"Copy Triage Prompt"}
                  </button>
                </div>
              `:o`
                <p class="helper-note">
                  Local runner is offline — start it to run an agent harness right here, or copy a ready-made prompt for Claude / Codex.
                </p>
                <div class="drawer-actions">
                  <button
                    type="button"
                    class="primary"
                    data-action="start-runner"
                    @click=${()=>this.emitStartRunner()}
                  >
                    Start Local Runner
                  </button>
                  <button
                    type="button"
                    data-copy-prompt-btn=${e.event_id}
                    @click=${()=>void this.copyTriagePrompt(e)}
                  >
                    ${this.copiedForEvent===e.event_id?"Copied":"Copy Triage Prompt"}
                  </button>
                </div>
              `:c}

        ${this.assistMode==="create"?this.writableSkills.length?o`
                <div class="create-grid">
                  <div class="field">
                    <label for="create-skill">Skill</label>
                    <select
                      id="create-skill"
                      .value=${this.createSkillId}
                      @change=${g=>{this.onCreateSkillChange(g.target.value)}}
                    >
                      ${this.writableSkills.map(g=>o`<option value=${g.id}>${g.title||this.humanizeSkillLabel(g.id)}</option>`)}
                    </select>
                  </div>
                  <div class="field">
                    <label for="create-title">Title</label>
                    <input
                      id="create-title"
                      type="text"
                      data-create-title=${e.event_id}
                      .value=${this.createTitle}
                      @input=${g=>{this.createTitle=g.target.value}}
                    />
                  </div>
                  ${h.map(g=>g.kind==="enum"&&g.values?.length?o`
                          <div class="field">
                            <label for=${`create-field-${g.name}`}>${g.label||this.humanizeSkillLabel(g.name)}</label>
                            <select
                              id=${`create-field-${g.name}`}
                              .value=${this.createFields[g.name]??g.values[0]}
                              @change=${v=>{this.createFields={...this.createFields,[g.name]:v.target.value}}}
                            >
                              ${g.values.map(v=>o`<option value=${v}>${v}</option>`)}
                            </select>
                          </div>
                        `:o`
                          <div class="field">
                            <label for=${`create-field-${g.name}`}>${g.label||this.humanizeSkillLabel(g.name)}</label>
                            <input
                              id=${`create-field-${g.name}`}
                              type="text"
                              .value=${this.createFields[g.name]??""}
                              @input=${v=>{this.createFields={...this.createFields,[g.name]:v.target.value}}}
                            />
                          </div>
                        `)}
                  <div class="field full-row">
                    <label for="create-notes">Notes (optional)</label>
                    <textarea
                      id="create-notes"
                      .value=${this.createNotes}
                      @input=${g=>{this.createNotes=g.target.value}}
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
    `}renderDetailPane(e){let t=this.diagnostics?.events?.[e.event_id],i=this.candidatesByEvent[e.event_id],s=!!this.candidatesLoadingByEvent[e.event_id],a=!!(!e.instance_page_id&&i?.some(v=>v.confidence==="high"||v.confidence==="medium")),d=this.humanizeStatus(e,t,{hasSuggestedCandidate:a}),l=Ur(e)||Qe(e,420),u=this.ingestDocByEvent[e.event_id],h=i?.[0],g=i?.slice(1)??[];return o`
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
          ${this.confirmDismissId===e.event_id?ce({message:`Dismiss "${e.title||e.event_id}" from Inbox?`,button:"Dismiss",detail:"Removes this item from your Inbox without assigning it to a record."},()=>void this.dismissInboxEvent(e),()=>{this.confirmDismissId=void 0},{busy:this.dismissingId===e.event_id,busyLabel:"Dismissing\u2026"}):c}
          <div class="event-meta">
            <span>${this.humanizeSkillLabel(e.label_skill)}</span>
            ${e.source?o`<span>· ${this.humanizeSkillLabel(e.source)}</span>`:c}
            ${e.at?o`<span title=${Z(e.at)}>· ${De(e.at)}</span>`:c}
          </div>
        </div>

        ${l||u&&h?.pageId!==u.pageId?o`
              <div class="preview-block">
                ${l?o`<p class="event-body">${l}</p>`:c}
                ${u&&h?.pageId!==u.pageId?o`<div class="linked-doc-row">
                      <span>Uploaded file: <strong>${u.title}</strong></span>
                      <button
                        type="button"
                        class="link"
                        @click=${()=>this.emitOpenPage(u.pageId)}
                      >
                        Open
                      </button>
                    </div>`:c}
              </div>
            `:c}

        ${d.hint?o`<div class="diag-line">${d.hint}</div>`:c}

        ${e.instance_page_id?(()=>{let m=ie(this.runtimes).onlineCount>0,b=this.humanizeSkillLabel(e.label_skill||"Skill"),y=!!this.transport?.captureEvent&&e.status!=="processed"&&!e.run_id&&!!e.label_skill&&!e.label_skill.startsWith("escurel:"),C=this.triggeredRunByEvent[e.event_id],w=this.triggeringEventKey===`${e.event_id}:run`,M=this.triggeringEventKey===`${e.event_id}:plan`,R=!!this.triggeringEventKey;return o`
                <section class="assigned-card">
                  <div class="assigned-info">
                    <span class="section-label">Assigned record</span>
                    <span class="assigned-title">${this.resolveTargetLabel(e.instance_page_id)}</span>
                  </div>
                  <div class="candidate-actions">
                    ${y&&m?o`<button
                            type="button"
                            class="primary"
                            data-run-assigned=${e.event_id}
                            ?disabled=${R}
                            @click=${()=>void this.triggerAssignedEvent(e,"run")}
                          >
                            ${w?o`<span class="escurel-spinner" aria-hidden="true"></span>Starting…`:`Run ${b}`}
                          </button>
                          <button
                            type="button"
                            data-plan-assigned=${e.event_id}
                            ?disabled=${R}
                            @click=${()=>void this.triggerAssignedEvent(e,"plan")}
                          >
                            ${M?o`<span class="escurel-spinner" aria-hidden="true"></span>Planning…`:`Plan ${b}`}
                          </button>`:y&&!m?o`<button
                            type="button"
                            class="primary"
                            data-action="start-runner"
                            @click=${()=>this.emitStartRunner()}
                          >
                            Start Local Runner
                          </button>`:c}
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
                        </button>`:C?o`<button
                            type="button"
                            data-open-run=${C.runId??C.eventId}
                            @click=${()=>this.emitOpenRun({...C.runId?{runId:C.runId}:{},eventId:C.eventId,skill:e.label_skill,pageId:e.instance_page_id})}
                          >
                            View run →
                          </button>`:c}
                  </div>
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
                      ${g.length?o`
                            <span class="section-label">Other close matches</span>
                            <div class="other-matches">
                              ${g.map(v=>o`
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
            ${Gr(e)?o`<details class="event-raw">
                  <summary>Raw event data</summary>
                  <pre>${ht(e.body??void 0)}</pre>
                </details>`:c}
          </div>
        </details>
      </div>
    `}renderLogEventCard(e){let t=Ur(e),i=this.humanizeStatus(e,void 0);return o`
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
          ${e.at?o`<span>· ${Z(e.at)}</span>`:c}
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
            ${Gr(e)?o`<details class="event-raw">
                  <summary>Raw event data</summary>
                  <pre>${ht(e.body??void 0)}</pre>
                </details>`:c}
          </div>
        </details>
      </article>
    `}renderInboxView(){let e=this.visibleInboxEvents;if(!e.length)return o`
        <div class="empty-state empty-state-margin" role="status">
          ${this.loading?"Loading inbox\u2026":"Inbox is clear. Capture an event to trigger a run."}
        </div>
      `;let t=e.filter(l=>!l.instance_page_id).length,i=e.length-t,s=t>0&&i>0,a=this.filteredQueueEvents,d=this.selectedEvent;return o`
      <div class="triage-split">
        <aside class="queue-pane" aria-label="Inbox queue">
          ${s?o`
                <div class="queue-filters" role="group" aria-label="Filter inbox items">
                  <button
                    type="button"
                    class="filter-chip"
                    data-queue-filter="all"
                    aria-pressed=${this.queueFilter==="all"?"true":"false"}
                    @click=${()=>{this.queueFilter="all"}}
                  >
                    All (${e.length})
                  </button>
                  <button
                    type="button"
                    class="filter-chip"
                    data-queue-filter="unassigned"
                    aria-pressed=${this.queueFilter==="unassigned"?"true":"false"}
                    @click=${()=>{this.queueFilter="unassigned"}}
                  >
                    Needs assignment (${t})
                  </button>
                  <button
                    type="button"
                    class="filter-chip"
                    data-queue-filter="assigned"
                    aria-pressed=${this.queueFilter==="assigned"?"true":"false"}
                    @click=${()=>{this.queueFilter="assigned"}}
                  >
                    Assigned (${i})
                  </button>
                </div>
              `:c}
          <div class="queue-list" @keydown=${this.onQueueKey}>
            ${a.map(l=>{let u=this.diagnostics?.events?.[l.event_id],h=this.candidatesByEvent[l.event_id],g=!!(!l.instance_page_id&&h?.some(y=>y.confidence==="high"||y.confidence==="medium")),v=this.humanizeStatus(l,u,{hasSuggestedCandidate:g}),m=v.label==="Match suggested"?"Suggested":v.label,b=d?.event_id===l.event_id;return o`
                <button
                  type="button"
                  class="inbox-row"
                  data-event-id=${l.event_id}
                  data-diag-state=${u?.state??""}
                  aria-current=${b?"true":"false"}
                  @click=${()=>this.selectEvent(l.event_id)}
                >
                  <div class="row-top">
                    <span class="row-title" title=${l.title||l.event_id}>
                      ${l.title||l.event_id}
                    </span>
                    ${l.at?o`<span class="row-date" title=${Z(l.at)}>${De(l.at)}</span>`:c}
                  </div>
                  <div class="row-bottom">
                    <span class="row-meta">
                      ${this.humanizeSkillLabel(l.label_skill)}${l.source?` \xB7 ${this.humanizeSkillLabel(l.source)}`:""}
                    </span>
                    <span class=${`row-state ${v.tone}`}>
                      <span class="event-status-dot" aria-hidden="true"></span>${m}
                    </span>
                  </div>
                </button>
              `})}
            ${this.inbox.hasMore?o`<button
                  type="button"
                  class="queue-more"
                  @click=${()=>void this.guard(()=>this.loadInbox(!0))}
                >
                  Load more
                </button>`:c}
          </div>
        </aside>
        <section class="detail-pane" aria-label="Selected inbox item">
          ${d?this.renderDetailPane(d):o`<div class="empty-state">Select an inbox item to triage it.</div>`}
        </section>
      </div>
    `}render(){let e=ie(this.runtimes),t=e.onlineCount>0,i=this.visibleInboxEvents.length,s=o`
      <span class=${`runner-pill ${t?"online":"offline"}`}>
        ${t?`${e.onlineCount} runner${e.onlineCount===1?"":"s"} online`:"No runner online"}
      </span>
      ${t?c:o`<button
            type="button"
            data-action="start-runner"
            @click=${()=>this.emitStartRunner()}
          >
            Start Local Runner
          </button>`}
      <button
        type="button"
        class="primary"
        data-action="toggle-capture"
        @click=${()=>{this.captureOpen=!this.captureOpen}}
      >
        ${this.captureOpen?"Close Drawer":"+ Run Skill"}
      </button>
      ${this.hideHeader?c:o`<button type="button" @click=${()=>void this.refresh()}>Refresh</button>`}
    `,a=!!(this.loading||this.assigningId||this.dismissingId||this.creating||this.harnessStartingFor||this.capturing||this.triggeringEventKey),d=this.dismissingId?"Dismissing inbox item\u2026":this.assigningId?"Assigning inbox item\u2026":this.creating?"Creating record\u2026":this.harnessStartingFor?"Starting harness\u2026":this.triggeringEventKey?"Starting skill run\u2026":this.capturing?"Capturing event\u2026":"Loading inbox\u2026";return o`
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

      ${this.renderCaptureDrawer()}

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
    `}};p([k({attribute:!1})],_.prototype,"transport",2),p([k({type:Boolean})],_.prototype,"hideHeader",2),p([k({type:String})],_.prototype,"initialEventId",2),p([k({type:Boolean})],_.prototype,"inlinePreview",2),p([k({type:Boolean})],_.prototype,"pushActive",2),p([f()],_.prototype,"tab",2),p([f()],_.prototype,"inbox",2),p([f()],_.prototype,"diagnostics",2),p([f()],_.prototype,"queueFilter",2),p([f()],_.prototype,"selectedEventId",2),p([f()],_.prototype,"log",2),p([f()],_.prototype,"logLabelFilter",2),p([f()],_.prototype,"skills",2),p([f()],_.prototype,"runtimes",2),p([f()],_.prototype,"loading",2),p([f()],_.prototype,"errorMessage",2),p([f()],_.prototype,"statusMessage",2),p([f()],_.prototype,"statusOpenPageId",2),p([f()],_.prototype,"candidatesByEvent",2),p([f()],_.prototype,"candidatesLoadingByEvent",2),p([f()],_.prototype,"ingestDocByEvent",2),p([f()],_.prototype,"resolvedTitlesByPage",2),p([f()],_.prototype,"assignDrafts",2),p([f()],_.prototype,"assigningId",2),p([f()],_.prototype,"canDismiss",2),p([f()],_.prototype,"confirmDismissId",2),p([f()],_.prototype,"dismissingId",2),p([f()],_.prototype,"assistExpandedByEvent",2),p([f()],_.prototype,"assistMode",2),p([f()],_.prototype,"spotlightQuery",2),p([f()],_.prototype,"spotlightSkill",2),p([f()],_.prototype,"spotlightResults",2),p([f()],_.prototype,"spotlightLoading",2),p([f()],_.prototype,"spotlightTouched",2),p([f()],_.prototype,"harnessChoice",2),p([f()],_.prototype,"harnessMode",2),p([f()],_.prototype,"harnessStartingFor",2),p([f()],_.prototype,"harnessTriageByEvent",2),p([f()],_.prototype,"copiedForEvent",2),p([f()],_.prototype,"createSkillId",2),p([f()],_.prototype,"createTitle",2),p([f()],_.prototype,"createNotes",2),p([f()],_.prototype,"createFields",2),p([f()],_.prototype,"creating",2),p([f()],_.prototype,"previewOpen",2),p([f()],_.prototype,"previewLoading",2),p([f()],_.prototype,"previewError",2),p([f()],_.prototype,"previewPage",2),p([f()],_.prototype,"captureOpen",2),p([f()],_.prototype,"captureSkill",2),p([f()],_.prototype,"capturePageId",2),p([f()],_.prototype,"captureTitle",2),p([f()],_.prototype,"captureBody",2),p([f()],_.prototype,"captureMode",2),p([f()],_.prototype,"captureHarness",2),p([f()],_.prototype,"capturing",2),p([f()],_.prototype,"lastCaptured",2),p([f()],_.prototype,"triggeringEventKey",2),p([f()],_.prototype,"triggeredRunByEvent",2);customElements.get("escurel-inbox-panel")||customElements.define("escurel-inbox-panel",_);function Bg(n){return new ve({workspace:n})}function Dg(n,r){let e=document.createElement("escurel-knowledge-explorer");return r.initialPageId&&(e.initialPageId=r.initialPageId),e.hostCapabilities=["show-runs","open-run","open-thread"],e.transport=new ve({workspace:r.workspace}),n.replaceChildren(e),e}function zg(n,r){let e=document.createElement("escurel-inspector-shell");return r.activeTab&&(e.activeTab=r.activeTab),r.initialQueryRef&&(e.initialQueryRef=r.initialQueryRef),r.defaultToolProfile&&(e.defaultToolProfile=r.defaultToolProfile),e.transport=new ve({workspace:r.workspace}),n.replaceChildren(e),e}function Og(n,r){let e=document.createElement("escurel-runs-panel");return r.initialRunId&&(e.initialRunId=r.initialRunId),r.pushActive!==void 0&&(e.pushActive=r.pushActive),e.transport=new ve({workspace:r.workspace}),n.replaceChildren(e),e}function Ng(n,r){let e=document.createElement("escurel-chat-panel");return r.channel&&(e.channel=r.channel),r.channels&&(e.channels=r.channels),e.transport=new ve({workspace:r.workspace}),n.replaceChildren(e),e}function Hg(n,r){let e=document.createElement("escurel-inbox-panel");return r.pushActive!==void 0&&(e.pushActive=r.pushActive),e.transport=new ve({workspace:r.workspace}),n.replaceChildren(e),e}export{En as AGENT_SKILL_ID,Or as EscurelChat,ke as EscurelChatPanel,Pr as EscurelDetails,_ as EscurelInboxPanel,z as EscurelInspectorShell,I as EscurelKnowledgeExplorer,je as EscurelOverview,pe as EscurelPageAsUi,Kt as EscurelReviewPreview,ne as EscurelRunDetail,Ke as EscurelRunTranscript,N as EscurelRunsPanel,Ge as EscurelSkillPage,ee as EscurelThreadCanvas,V as EscurelTriggerDialog,Is as KNOWLEDGE_EXTRA_TOOL_NAMES,Es as KNOWLEDGE_PROFILE_TOOL_NAMES,Ps as KNOWLEDGE_PROFILE_TOOL_SET,oh as MAX_ZOOM,sh as MIN_ZOOM,Nd as NIDOREL_LIGHT_CSS,js as NIDOREL_LIGHT_TOKENS,rn as PERSONAL_PROFILE_TOOL_NAMES,Cs as PERSONAL_PROFILE_TOOL_SET,Ys as RUN_CONTROL_LABEL,Xs as RUN_CONTROL_RESULT_LABEL,ve as TauriTransport,In as buildApprovalEvent,An as buildListInstancesArgs,_t as buildManualTriggerEvent,Js as buildRunControlEvent,Pn as buildSearchArgs,ad as buildThreadGraph,ji as clampZoom,Wr as collectRecentRuns,Bg as createTauriTransport,xr as deriveCapabilities,kn as fieldRows,mt as filterToolsByProfile,Ui as fitToBounds,pa as isDuplicateDocumentBody,Ng as mountEscurelChat,Dg as mountEscurelExplorer,Hg as mountEscurelInbox,zg as mountEscurelInspector,Og as mountEscurelRuns,Fn as normalizeNeighbours,yr as normalizeToolDescriptors,Gi as panToReveal,Wi as personIcon,Ln as resolveCapabilities,Tt as sendRunControlViaTransport,wt as splitButton,ie as summarizeOnlineRuntimes,B as theme,Mn as toServerNeighbourDirection,Vi as typeIcon,Cn as unwrapMcpToolResult,Br as zoomAboutPoint};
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
