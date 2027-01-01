import {installLayout} from './layout.mjs';
import {platform} from './platform.mjs';

const eventValue=event=>({x:event.offsetX,y:event.offsetY,button:event.button===2?2:event.button===1?4:1,buttons:event.buttons,accepted:false,modifiers:(event.shiftKey?33554432:0)|(event.ctrlKey?67108864:0)|(event.altKey?134217728:0)|(event.metaKey?268435456:0)});
const px = value => `${Number(value)||0}px`;
const textTypes = new Set(['Text','Label']);
const editTypes = new Set(['TextField','TextInput','TextArea','TextEdit']);
const buttonTypes = new Set(['Button','AbstractButton','ToolButton','RoundButton','MenuItem','TabButton','CheckBox','RadioButton','Switch']);

export class DOMRenderer {
  constructor(runtime,host,options = {}) {
    this.runtime=runtime;this.host=host;this.options=options;this.native=new Map();
    platform(runtime,options);installLayout(runtime);
    runtime.onChange=()=>this.paint();
    host.style.cssText='position:relative;width:100%;height:100%;overflow:hidden;isolation:isolate;';
    this.observer=new ResizeObserver(()=>this.resize());this.observer.observe(host);
    this.keyHandler=event=>this.key(event);
    host.addEventListener('keydown',this.keyHandler);
    host.tabIndex=-1;
  }
  mount(name,properties={}) {
    const root=this.runtime.create(name,properties);
    this.root=root;this.resize();this.runtime.flush();this.paint();return root;
  }
  resize() {
    if (!this.root) return;
    const box=this.host.getBoundingClientRect();
    this.root.set('width',box.width);this.root.set('height',box.height);
    this.runtime.flush();
  }
  imageURL(source) { return this.options.resolveImage?.(String(source)) ?? String(source ?? ''); }
  make(n) {
    const type=n.type;
    let el;
    if (this.native.has(type)) el=this.native.get(type)(n);
    else if (type==='Image'||type==='AnimatedImage'||type==='BorderImage') el=document.createElement('img');
    else if (editTypes.has(type)) {
      el=document.createElement('div');
      n.editor=document.createElement(type==='TextArea'||type==='TextEdit'?'textarea':'input');
      n.editor.style.cssText='position:absolute;inset:0;width:100%;height:100%;box-sizing:border-box;border:0;background:transparent;font:inherit;color:inherit;outline:0;z-index:1;';
      el.append(n.editor);
    }
    else if (type==='Slider') {
      el=document.createElement('div');n.sliderInput=document.createElement('input');n.sliderInput.type='range';
      n.sliderInput.style.cssText='position:absolute;inset:0;width:100%;height:100%;margin:0;z-index:1;';el.append(n.sliderInput);
    }
    else if (type==='ComboBox') el=document.createElement('select');
    else if (buttonTypes.has(type)) { el=document.createElement('button');el.type='button'; }
    else if (type==='Shape') el=document.createElementNS('http://www.w3.org/2000/svg','svg');
    else if (type==='Canvas') el=document.createElement('canvas');
    else el=document.createElement('div');
    el.dataset.benuiType=type;el.dataset.benuiId=n.id;
    if(n.componentIds?.length)el.dataset.componentId=n.componentIds.at(-1);
    el.style.position='absolute';el.style.boxSizing='border-box';el.style.margin='0';
    el.style.border='none';el.style.padding='0';el.style.background='transparent';
    if (type==='Image') {
      el.draggable=false;
      el.addEventListener('load',()=>{ n.set('status',1);n.set('sourceSize.width',el.naturalWidth);n.set('sourceSize.height',el.naturalHeight); });
      el.addEventListener('error',()=>n.set('status',3));
    }
    el.addEventListener('pointerenter',()=>{ n.set('hovered',true);n.set('containsMouse',true);n.event('entered')(); });
    el.addEventListener('pointerleave',()=>{ n.set('hovered',false);n.set('containsMouse',false);n.event('exited')(); });
    if (type==='MouseArea'||buttonTypes.has(type)) {
      el.addEventListener('pointerdown',event=>{
        if (!n.get('enabled')) return;
        el.setPointerCapture(event.pointerId);n.set('pressed',true);n.set('down',true);
        n.set('mouseX',event.offsetX);n.set('mouseY',event.offsetY);n.event('pressed')(eventValue(event));
      });
      el.addEventListener('pointerup',event=>{
        n.set('pressed',false);n.set('down',false);n.event('released')(eventValue(event));
      });
      el.addEventListener('pointercancel',()=>{n.set('pressed',false);n.set('down',false);n.event('canceled')();});
      el.addEventListener('click',event=>{
        if (!n.get('enabled')) return;
        if(n.get('checkable')||['Switch','CheckBox','RadioButton'].includes(type))n.set('checked',!n.get('checked'));
        const value=eventValue(event);n.event('clicked')(value);if(value.accepted||!n.get('propagateComposedEvents'))event.stopPropagation();
        if(n.type==='MenuItem'){
          if(n.get('subMenu')?.$node)n.get('subMenu').$node.methods.popup(n.proxy,n.get('width'),0);
          else{n.event('triggered')();n.get('menu')?.$node?.methods.close();}
        }
        this.runtime.flush();
      });
      el.addEventListener('dblclick',event=>n.event('doubleClicked')(eventValue(event)));
      el.addEventListener('pointermove',event=>{
        n.set('mouseX',event.offsetX);n.set('mouseY',event.offsetY);n.event('positionChanged')(eventValue(event));
      });
    }
    if(editTypes.has(type)) {
      const input=n.editor;
      input.addEventListener('input',()=>{n.set('text',input.value);n.event('textEdited')();});
      input.addEventListener('keydown',event=>{if(event.key==='Enter')n.event('accepted')();});
      input.addEventListener('focus',()=>{n.set('activeFocus',true);this.runtime.window?.set('activeFocusItem',n.proxy);});
      input.addEventListener('blur',()=>{n.set('activeFocus',false);n.event('editingFinished')();});
      input.addEventListener('select',()=>{n.set('cursorPosition',input.selectionStart);n.set('selectionStart',input.selectionStart);n.set('selectionEnd',input.selectionEnd);});
    }
    if(type==='Slider') {
      n.sliderInput.addEventListener('input',()=>{n.set('value',Number(n.sliderInput.value));n.event('moved')();});
      n.sliderInput.addEventListener('pointerdown',event=>{n.sliderInput.setPointerCapture(event.pointerId);n.set('pressed',true);});
      n.sliderInput.addEventListener('pointerup',()=>n.set('pressed',false));
      n.sliderInput.addEventListener('pointercancel',()=>n.set('pressed',false));
    }
    if(type==='ScrollBar'&&n.scrollTo){
      let grab=0;
      const drag=event=>{
        const horizontal=n.get('orientation')===1;
        const bounds=el.getBoundingClientRect();
        const length=horizontal?bounds.width:bounds.height;
        if(!length)return;
        const offset=(horizontal?event.clientX-bounds.left:event.clientY-bounds.top)/length;
        const thumb=n.get('visualSize');
        if(event.type==='pointerdown'){
          const delta=offset-n.get('visualPosition');
          grab=delta>=0&&delta<=thumb?delta:thumb/2;
          el.setPointerCapture(event.pointerId);
          n.set('pressed',true);
        }
        if(thumb<1)n.scrollTo((offset-grab)*(1-n.get('size'))/(1-thumb));
        event.preventDefault();
      };
      el.addEventListener('pointerdown',event=>{if(n.get('interactive'))drag(event);});
      el.addEventListener('pointermove',event=>{if(n.get('pressed'))drag(event);});
      el.addEventListener('lostpointercapture',()=>n.set('pressed',false));
    }
    if(type==='ComboBox')el.addEventListener('change',()=>{n.set('currentIndex',el.selectedIndex);n.event('activated')(el.selectedIndex);});
    if(['Flickable','ListView','GridView','TreeView','ScrollView'].includes(type)) {
      const pinBars=()=>{
        for(const key of ['ScrollBar.vertical','ScrollBar.horizontal']){
          const bar=n.get(key)?.$node?.element;
          if(bar)bar.style.translate=px(el.scrollLeft)+' '+px(el.scrollTop);
        }
      };
      n.pinBars=pinBars;
      el.addEventListener('scroll',()=>{
        pinBars();
        if(!n.alive)return;
        if(Math.abs(el.scrollLeft-n.get('contentX'))>=1)n.set('contentX',el.scrollLeft);
        if(Math.abs(el.scrollTop-n.get('contentY'))>=1)n.set('contentY',el.scrollTop);
      });
    }
    el.addEventListener('wheel',event=>{
      const value={...eventValue(event),angleDelta:{x:-event.deltaX,y:-event.deltaY},pixelDelta:{x:-event.deltaX,y:-event.deltaY}};
      n.event('wheel')(value);if(value.accepted)event.preventDefault();
    },{passive:false});
    n.element=el;
    if(n.get('activeFocus'))queueMicrotask(()=>{if(n.alive&&n.get('activeFocus')){el.tabIndex=-1;(n.editor??el).focus({preventScroll:true});}});
    return el;
  }
  attachHandlers(n){
    for(const handler of n.children){
      if(handler.domAttached||!['TapHandler','HoverHandler','WheelHandler'].includes(handler.type))continue;
      const el=n.element;if(!el)continue;handler.domAttached=true;
      const listen=(name,callback,options)=>{el.addEventListener(name,callback,options);handler.disposers.push(()=>el.removeEventListener(name,callback,options));};
      const point=event=>({position:{x:event.offsetX,y:event.offsetY},scenePosition:{x:event.clientX,y:event.clientY},pressed:!!event.buttons});
      if(handler.type==='HoverHandler'){
        listen('pointerenter',()=>handler.set('hovered',true));listen('pointerleave',()=>handler.set('hovered',false));
        listen('pointermove',event=>handler.set('point',point(event)));
      }else if(handler.type==='TapHandler'){
        n.hasAccessibleAction=true;
        listen('pointerdown',event=>{if(handler.get('enabled')){handler.set('pressed',true);handler.set('point',point(event));}});
        listen('pointerup',()=>handler.set('pressed',false));listen('pointercancel',()=>handler.set('pressed',false));
        for(const[name,signal]of [['click','tapped'],['dblclick','doubleTapped']])listen(name,event=>{
          const button=event.button===2?2:event.button===1?4:1;
          if(!handler.get('enabled')||handler.get('acceptedButtons')&&!(handler.get('acceptedButtons')&button))return;
          handler.event(signal)(point(event),button);event.stopPropagation();this.runtime.flush();
        });
        listen('keydown',event=>{if((event.key==='Enter'||event.key===' ')&&event.target===el&&handler.get('enabled')){event.preventDefault();event.stopPropagation();handler.event('tapped')({position:{x:n.get('width')/2,y:n.get('height')/2}},1);this.runtime.flush();}});
      }else listen('wheel',event=>{
        if(!handler.get('enabled'))return;
        const horizontal=handler.get('orientation')===1;
        if(horizontal?!event.deltaX:!event.deltaY)return;
        const pixels=event.deltaMode===0;
        const wheel={x:event.offsetX,y:event.offsetY,modifiers:eventValue(event).modifiers,angleDelta:{x:pixels?0:-event.deltaX*40,y:pixels?0:-event.deltaY*40},pixelDelta:{x:pixels?-event.deltaX:0,y:pixels?-event.deltaY:0},device:{type:1,name:pixels?'Browser pixel wheel':'Browser line wheel'},phase:0,isEndEvent:false,inverted:false,accepted:true};
        handler.event('wheel')(wheel);
        if(wheel.accepted){event.preventDefault();event.stopPropagation();}
        this.runtime.invalidate();
      },{passive:false});
    }
  }
  paint() {
    if(!this.root)return;
    document.title=String(this.root.get('title')||this.options.name||'BenUI');
    for(const node of this.runtime.overlays)if(node.element){
      let visible=!!node.get('visible'),parent=node.parent;
      while(visible&&parent){visible=!!parent.get('visible');parent=parent.parent;}
      node.element.style.display=visible?'block':'none';
      if(node.backdrop)node.backdrop.style.display=visible?'block':'none';
    }
    for(const node of this.runtime.effects)if(node.get('source')?.$node?.paintDirty)node.markForPaint();
    const visit=(n,parent)=>{
      if(!n.visual)return;
      if(n.element&&!n.paintDirty&&!n.childPaintDirty)return;
      if(['Popup','Menu','Dialog','Drawer','ToolTip'].includes(n.type)||n!==this.root&&['Window','ApplicationWindow'].includes(n.type))parent=this.root.element??parent;
      const el=n.element??this.make(n);if(el.parentNode!==parent)parent.append(el);
      this.attachHandlers(n);
      const changed=n.paintDirty;
      if(changed){this.style(n,el);n.paintDirty=false;}
      if(!n.get('visible'))return;
      n.childPaintDirty=false;
      if(n.editor&&n.selectionPending){
        n.selectionPending=false;
        const start=n.get('selectionStart'),end=n.get('selectionEnd');
        n.editor.setSelectionRange(start,end,n.get('cursorPosition')===start?'backward':'forward');
      }
      if(n.get('activeFocus')&&this.runtime.window?.get('activeFocusItem')===n.proxy&&!el.contains(document.activeElement)&&!n.focusQueued){
        n.focusQueued=true;queueMicrotask(()=>{n.focusQueued=false;if(n.alive&&n.get('activeFocus')&&n.get('visible')){el.tabIndex=-1;(n.editor??el).focus({preventScroll:true});}});
      }
      if(n.type==='Shape'){
        if(changed||n.children.some(child=>child.paintDirty||child.children.some(c=>c.paintDirty)))this.shape(n,el);
        for(const child of n.children){child.paintDirty=false;for(const c of child.children)c.paintDirty=false;}
      }
      else for(const child of n.children){visit(child,el);if(n.get('background')===child.proxy&&child.element)child.element.style.zIndex='-1';}
      if(changed)n.pinBars?.();
    };
    visit(this.root,this.host);
  }
  style(n,el) {
    const g=key=>n.get(key),s=el.style;
    s.left=px(g('x'));s.top=px(g('y'));s.width=px(g('width'));s.height=px(g('height'));
    s.display=g('visible')?'block':'none';s.opacity=String(g('opacity')??1);
    s.zIndex=String(g('z')||0);s.overflow=g('clip')?'hidden':'visible';
    if(['Popup','Menu','Dialog','Drawer','ToolTip'].includes(n.type)){
      const point=this.runtime.mapPoint(n.parent,this.root,g('x')||0,g('y')||0);
      s.left=px(Math.max(0,Math.min(point.x,(this.root?.get('width')||0)-(g('width')||0))));
      s.top=px(Math.max(0,Math.min(point.y,(this.root?.get('height')||0)-(g('height')||0))));
      s.zIndex=String(1000+(g('z')||0));
    }
    if(n!==this.root&&['Window','ApplicationWindow'].includes(n.type)){
      s.zIndex=String(900+(g('z')||0));
      s.left=px(n.explicitX?g('x'):Math.max(0,(this.root.get('width')-g('width'))/2));
      s.top=px(n.explicitY?g('y'):Math.max(0,(this.root.get('height')-g('height'))/2));
      s.background=String(g('color')||g('palette.window')||this.runtime.palette.window);
      s.boxShadow='0 8px 36px #0008';
    }
    s.transform=`rotate(${g('rotation')||0}deg) scale(${g('scale')??1})`;
    const interactive=editTypes.has(n.type)||buttonTypes.has(n.type)||['MouseArea','Slider','ComboBox','ScrollBar','Flickable','ListView','GridView','TreeView','ScrollView','Popup','Menu','Dialog','Drawer'].includes(n.type)||n.children.some(child=>['TapHandler','HoverHandler','WheelHandler'].includes(child.type));
    s.pointerEvents=g('enabled')&&interactive?'auto':'none';
    s.fontFamily=g('font.family')||'sans-serif';s.fontSize=px(g('font.pixelSize')||14);
    s.fontWeight=g('font.bold')?'700':String(g('font.weight')||400);
    s.fontStyle=g('font.italic')?'italic':'normal';s.borderRadius=px(g('radius'));
    if(g('objectName'))el.dataset.objectName=g('objectName');
    if(g('ToolTip.text'))el.title=String(g('ToolTip.text'));
    else el.removeAttribute('title');
    if(n.hasAccessibleAction||n.type==='MouseArea'){
      const label=node=>{if(node.get('text'))return node.get('text');for(const child of node.children){if(!child.get('visible'))continue;const text=label(child);if(text)return text;}return '';};
      el.setAttribute('role','button');el.tabIndex=g('enabled')?0:-1;
      el.setAttribute('aria-label',String(g('Accessible.name')||g('modelData')?.text||label(n)||g('tip')||''));
    }
    if(['Popup','Menu','Dialog','Drawer','ToolTip'].includes(n.type)){
      s.zIndex=String(1000+(g('z')||0));
      if(g('modal')){
        if(!n.backdrop){n.backdrop=document.createElement('div');this.root.element.append(n.backdrop);n.disposers.push(()=>n.backdrop.remove());n.backdrop.addEventListener('click',event=>{event.stopPropagation();if(g('closePolicy')&2)n.methods.close();});}
        const overlay=g('Overlay.modal')?.$node;
        n.backdrop.style.cssText=`position:absolute;inset:0;z-index:${999+(g('z')||0)};pointer-events:auto;background:${overlay?.get('color')||'transparent'};display:${g('visible')?'block':'none'}`;
      }
    }
    if(n.type==='Rectangle'||n===this.root)s.background=String(g('color')||'transparent');
    if(g('border.width'))s.border=`${px(g('border.width'))} solid ${g('border.color')||'transparent'}`;
    if(textTypes.has(n.type)) {
      const text=String(g('text')??'');
      // Rich text is sanitized; BenUI markup never becomes executable HTML.
      if(g('textFormat')===1||g('textFormat')===2&&/<[a-z][\s\S]*>/i.test(text)) {
        if(el.dataset.text!==text){el.replaceChildren(sanitizeText(text));el.dataset.text=text;}
      } else if(el.textContent!==text)el.textContent=text;
      s.color=String(g('color')||'inherit');s.whiteSpace=g('wrapMode')?'pre-wrap':'pre';
      s.lineHeight=px((g('font.pixelSize')||14)*1.25);
      const space=Math.max(0,g('height')-g('implicitHeight'));
      const shift=g('verticalAlignment')===128?space/2:g('verticalAlignment')===64?space:0;
      s.textAlign=g('horizontalAlignment')===4?'center':g('horizontalAlignment')===2?'right':'left';
      s.paddingLeft=px(g('leftPadding'));s.paddingRight=px(g('rightPadding'));
      s.paddingTop=px((g('topPadding')||0)+shift);s.paddingBottom=px(g('bottomPadding'));
      s.overflowWrap=g('wrapMode')===3?'anywhere':'normal';
      s.overflow='hidden';s.textOverflow=g('elide')===1?'ellipsis':'clip';
      s.textAlign=g('horizontalAlignment')===4?'center':g('horizontalAlignment')===2?'right':'left';
      s.userSelect=g('selectByMouse')?'text':'none';
    } else if(editTypes.has(n.type)) {
      const input=n.editor;
      if(input.value!==String(g('text')??''))input.value=String(g('text')??'');
      if(input.tagName==='INPUT')input.type=g('echoMode')===2?'password':'text';
      input.placeholder=String(g('placeholderText')??'');input.readOnly=!!g('readOnly');
      const previous=n.parent?.children.slice(0,n.parent.children.indexOf(n)).reverse().find(n=>n.get('visible')&&textTypes.has(n.type));
      input.setAttribute('aria-label',String(g('Accessible.name')||previous?.get('text')||g('placeholderText')||'Text'));
      input.style.color=String(g('color')||'inherit');
      input.style.paddingLeft=px(g('leftPadding'));input.style.paddingRight=px(g('rightPadding'));
    } else if(buttonTypes.has(n.type)) {
      el.disabled=!g('enabled');el.setAttribute('aria-label',g('text')||g('Accessible.name')||g('tip')||'');
      if(!g('contentItem')){
        if(!n.buttonLabel){n.buttonLabel=document.createTextNode('');el.prepend(n.buttonLabel);}
        n.buttonLabel.data=String(g('text')??'');
        const indicator=g('indicator')?.$node;
        s.paddingLeft=px(indicator?indicator.get('width')+g('spacing'):g('leftPadding'));
        if(!g('background')&&n.type==='Button'){
          s.background=String(g('highlighted')?this.runtime.palette.highlight:this.runtime.palette.button);
          s.borderRadius=px(g('radius')||5);
        }
      }
      if(['RadioButton','CheckBox','Switch'].includes(n.type)){
        el.setAttribute('role',n.type==='RadioButton'?'radio':n.type==='Switch'?'switch':'checkbox');
        el.setAttribute('aria-checked',String(!!g('checked')));
      }
      s.color=String(g('color')||'inherit');s.cursor='pointer';
    } else if(n.type==='Image'||n.type==='AnimatedImage'||n.type==='BorderImage') {
      const source=this.imageURL(g('source'));
      if(source&&el.getAttribute('src')!==source){el.src=source;n.set('status',2,true);}
      s.objectFit=g('fillMode')===2?'cover':g('fillMode')===0?'fill':'contain';
    } else if(n.type==='Slider') {
      const input=n.sliderInput;
      input.min=g('from')??0;input.max=g('to')??1;input.step=g('stepSize')||'any';input.value=g('value')??0;
      input.style.opacity=g('background')||g('handle')?'0':'1';
      input.disabled=!g('enabled');input.setAttribute('aria-label',g('Accessible.name')||g('tip')||'Slider');
    } else if(n.type==='ComboBox') {
      const model=g('model')||[];const role=g('textRole');
      const labels=Array.from(model,v=>String(role?v[role]:v));const signature=JSON.stringify(labels);
      if(el.dataset.model!==signature){el.replaceChildren(...labels.map(t=>new Option(t)));el.dataset.model=signature;}
      el.selectedIndex=g('currentIndex')||0;
    }
    if(n.type==='RectangularShadow'){
      const offset=g('offset')||{x:0,y:0};
      s.boxShadow=`${px(offset.x)} ${px(offset.y)} ${px(g('blur'))} ${px(g('spread'))} ${g('color')}`;
    }
    if(n.type==='ShaderEffectSource'){
      s.backdropFilter=`blur(${px(g('blur')||0)})`;
    }
    if(n.type==='MultiEffect'){
      const source=g('source')?.$node;
      if(source?.type==='Image'){
        const url=this.imageURL(source.get('source'));
        if(Number(g('colorization'))>0){s.maskImage=`url(${JSON.stringify(url)})`;s.maskSize='100% 100%';s.maskRepeat='no-repeat';s.backgroundColor=String(g('colorizationColor')||'currentColor');}
        else{s.backgroundImage=`url(${JSON.stringify(url)})`;s.backgroundSize='100% 100%';s.backgroundRepeat='no-repeat';}
      }
      const filters=[];
      if(g('blurEnabled'))filters.push(`blur(${px((g('blur')||0)*(g('blurMax')||32))})`);
      if(g('shadowEnabled'))filters.push(`drop-shadow(${px(g('shadowHorizontalOffset'))} ${px(g('shadowVerticalOffset'))} ${px((g('shadowBlur')||0)*16)} ${g('shadowColor')||'#0008'})`);
      if(filters.length)s.filter=filters.join(' ');
    }
    if(['Flickable','ListView','GridView','TreeView','ScrollView'].includes(n.type)){
      const vertical=g('ScrollBar.vertical')?.$node,horizontal=g('ScrollBar.horizontal')?.$node;
      s.overflow='auto';s.scrollbarWidth=vertical||horizontal||this.options.hideNativeScrollbars?'none':'thin';
      if(Math.abs(el.scrollTop-(g('contentY')||0))>1)el.scrollTop=g('contentY')||0;
      if(Math.abs(el.scrollLeft-(g('contentX')||0))>1)el.scrollLeft=g('contentX')||0;
    }
    if(n.get('gradient')?.$node){
      const gradient=n.get('gradient').$node;
      const stops=gradient.children.map(c=>`${c.get('color')} ${Number(c.get('position'))*100}%`).join(',');
      s.background=`linear-gradient(${gradient.get('orientation')===1?'90deg':'180deg'},${stops})`;
    }
  }
  shape(n,svg) {
    const ns='http://www.w3.org/2000/svg';
    const paths=[];
    for(const shape of n.children){
      if(shape.type!=='ShapePath')continue;
      const path=document.createElementNS(ns,'path');
      const data=`M${shape.get('startX')||0} ${shape.get('startY')||0} `+shape.children.map(p=>p.type==='PathSvg'?p.get('path'):p.type==='PathMove'?`M${p.get('x')} ${p.get('y')}`:p.type==='PathLine'?`L${p.get('x')} ${p.get('y')}`:'').join(' ');
      path.setAttribute('d',data);path.setAttribute('fill',String(shape.get('fillColor')||'none'));
      path.setAttribute('stroke',String(shape.get('strokeColor')||'none'));path.setAttribute('stroke-width',String(shape.get('strokeWidth')??1));
      path.setAttribute('stroke-linecap',shape.get('capStyle')===32?'round':'butt');path.setAttribute('stroke-linejoin',shape.get('joinStyle')===128?'round':'miter');
      paths.push(path);
    }
    svg.replaceChildren(...paths);
  }
  key(event) {
    const named={Escape:16777216,Tab:16777217,Backspace:16777219,Enter:16777220,Delete:16777223,ArrowLeft:16777234,ArrowUp:16777235,ArrowRight:16777236,ArrowDown:16777237};
    const value={key:named[event.key]??event.key.toUpperCase().charCodeAt(0),text:event.key.length===1?event.key:'',isAutoRepeat:event.repeat,accepted:false,modifiers:(event.shiftKey?33554432:0)|(event.ctrlKey?67108864:0)|(event.altKey?134217728:0)|(event.metaKey?268435456:0)};
    let node=[...this.runtime.nodes].find(n=>n.element===event.target||n.editor===event.target)??this.root;
    while(node&&!value.accepted){node.event('Keys.pressed')(value);node=node.parent;}
    if(value.accepted)event.preventDefault();this.runtime.flush();
  }
  dispose(){this.observer.disconnect();this.runtime.dispose();this.host.removeEventListener('keydown',this.keyHandler);}
}

function sanitizeText(html){
  const template=document.createElement('template');template.innerHTML=html;
  const allowed=new Set(['B','STRONG','I','EM','U','S','BR','P','SPAN','A','SMALL','SUB','SUP','UL','OL','LI']);
  for(const el of [...template.content.querySelectorAll('*')]){
    if(!allowed.has(el.tagName)){el.replaceWith(document.createTextNode(el.textContent));continue;}
    for(const attr of [...el.attributes])if(attr.name!=='href')el.removeAttribute(attr.name);
    if(el.hasAttribute('href')&&!/^(https?:|mailto:|#)/i.test(el.getAttribute('href')))el.removeAttribute('href');
  }
  return template.content;
}
