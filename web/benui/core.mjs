import {Viewport} from './viewport.mjs';
import {Interpreter, Scope} from './expressions.mjs';
import {color} from './platform.mjs';

export function signal(onError) {
  const listeners = new Set();
  const emit = (...args) => { for (const listener of [...listeners]) {try{listener(...args);}catch(error){if(onError)onError(error);else throw error;}} };
  emit.connect = callback => { listeners.add(callback); return () => listeners.delete(callback); };
  emit.disconnect = callback => listeners.delete(callback);
  return emit;
}

export class Pending extends Error {
  constructor(key,promise){super(`BenUI service data is loading: ${key}`);this.key=key;this.promise=promise;}
}

const numeric = 'x y z width height implicitWidth implicitHeight minimumWidth minimumHeight maximumWidth maximumHeight spacing padding leftPadding rightPadding topPadding bottomPadding radius border.width contentX contentY contentWidth contentHeight leftMargin rightMargin topMargin bottomMargin originX originY currentIndex count columns rows cellWidth cellHeight preferredWidth preferredHeight value from to position progress'.split(' ');
const flags = {visible:true,enabled:true,opacity:1,scale:1,rotation:0,clip:false,focus:false,activeFocus:false,hovered:false,pressed:false,down:false,checked:false,running:false,repeat:false,interval:1000,active:true};
const groups = new Set(['anchors','font','border','Layout','palette','icon','Keys','Component','Window','ScrollBar','Drag','Accessible','ToolTip','layer','easing','StackView']);
const invisibleTypes = new Set(['QtObject','Timer','Connections','Component','Binding','Settings','Shortcut','Action','ActionGroup','ButtonGroup','ListModel','ListElement','Gradient','GradientStop','FontLoader','FontMetrics','TextMetrics','SystemPalette','State','PropertyChanges','Transition','NumberAnimation','ColorAnimation','PropertyAnimation','SequentialAnimation','ParallelAnimation','PauseAnimation','SpringAnimation','Behavior','WheelHandler','DragHandler','TapHandler','HoverHandler','PointHandler','WindowState','WindowPlacement','GlobalMenu','DBusMenuBar','SystemTrayIcon','IconTheme']);
const itemTypes = 'Item FocusScope MouseArea Rectangle Window ApplicationWindow Row Column Flow Grid RowLayout ColumnLayout GridLayout StackLayout StackView SplitView Pane Control Frame GroupBox ScrollView Flickable ListView GridView TableView TreeView Repeater Loader Image AnimatedImage BorderImage Text Label TextInput TextEdit TextField TextArea Button AbstractButton ToolButton RoundButton CheckBox RadioButton Switch Slider RangeSlider ProgressBar BusyIndicator SpinBox ComboBox Dialog Popup Menu MenuItem MenuSeparator ToolTip TabBar TabButton ToolBar StatusBar Page Drawer Canvas Shape ShapePath Path PathSvg PathMove PathLine PathCubic PathQuad ShaderEffect MultiEffect OpacityMask RectangularGlow DropShadow'.split(' ');

const polishTypes=new Set(['Menu','Binding','ListModel','Timer','Settings','Loader','Repeater','Instantiator','ListView','GridView','TableView','TreeView']);
const overlayTypes=new Set(['Popup','Menu','Dialog','Drawer','ToolTip']);

export class Node {
  constructor(runtime,type,parent) {
    this.runtime = runtime; this.type = type; this.parent = parent;
    this.children = []; this.values = new Map(); this.bindings = new Map();
    this.dependents = new Map(); this.aliases = new Map(); this.methods = {};
    this.signals = new Map(); this.disposers = []; this.groups = new Map();
    this.propertyTypes = new Map();
    this.visual = !invisibleTypes.has(type); this.alive = true;this.paintDirty=true;
    if(type==='Repeater')this.visual=false;
    this.id = runtime.nextId++;
    for (const key of numeric) this.values.set(key,0);
    for (const [key,value] of Object.entries(flags)) this.values.set(key,value);
    if(['Popup','Menu','Dialog','Drawer','ToolTip','Window','ApplicationWindow'].includes(type))this.values.set('visible',false);
    for (const key of ['text','title','source','placeholderText','objectName','color']) this.values.set(key,'');
    // Unqualified status bindings must subscribe before the first image request.
    if (['Image','AnimatedImage','BorderImage'].includes(type)) this.values.set('status',0);
    this.proxy = new Proxy(this,{
      get:(target,key) => {
        if (key === '$node') return target;
        if (key === 'then' || typeof key === 'symbol') return undefined;
        if (Object.hasOwn(target.methods,key)) return target.methods[key];
        if (groups.has(key)) return target.values.has(key) || target.bindings.has(key) ? target.get(key) : target.group(key);
        if (key === 'parent') return target.parent?.proxy ?? null;
        if (key === 'children' || key === 'data') return target.children.map(n => n.proxy);
        if (key === 'childrenRect') return target.bounds();
        if (target.signals.has(key) && !target.values.has(key) && !target.bindings.has(key)) return target.signals.get(key);
        if (key.endsWith('Changed')) return target.event(key);
        if (['left','right','top','bottom','horizontalCenter','verticalCenter','baseline'].includes(key)) return {node:target,edge:key};
        return target.get(key);
      },
      set:(target,key,value) => { target.set(key,value); return true; },
      has:(target,key) => key === 'parent' || key === 'children' || key === 'data' || key === 'childrenRect' || groups.has(key) || target.values.has(key) || target.bindings.has(key) || target.aliases.has(key) || Object.hasOwn(target.methods,key) || target.signals.has(key) || key.endsWith('Changed'),
    });
    runtime.nodes.add(this);
    if(polishTypes.has(type))runtime.polishNodes.add(this);
    if(overlayTypes.has(type))runtime.overlays.add(this);
    if(type==='MultiEffect')runtime.effects.add(this);
    runtime.geometry.add(this);
    if (parent) {parent.children.push(this);parent.set('@childrenRevision',(parent.get('@childrenRevision')||0)+1,true);}
    if(['Flickable','ListView','GridView','TreeView'].includes(type)){
      this.flickContent=new Node(runtime,'Item',this);
      this.values.set('contentItem',this.flickContent.proxy);
    }
    if(['ApplicationWindow','Page'].includes(type)){
      this.pageContent=new Node(runtime,'Item',this);
      this.values.set('contentItem',this.pageContent.proxy);
      this.defaultTarget=()=>this.pageContent;
    }
    if(type==='Slider'){
      this.values.set('to',1);
      runtime.bind(this,'position',()=>{const from=Number(this.get('from'))||0,to=Number(this.get('to'))||0;return to===from?0:Math.max(0,Math.min(1,(Number(this.get('value'))-from)/(to-from)));});
      runtime.bind(this,'visualPosition',()=>this.get('mirrored')?1-this.get('position'):this.get('position'));
    }
    this.methods.destroy = () => this.destroy();
    if(['TextField','TextInput','TextArea','TextEdit'].includes(type)) {
      // Popup.open() and selectAll() may run in the same handler before the
      // editor is mounted. Record the selection for that first paint too.
      const content=()=>String(this.get('text')??'');
      const clamp=offset=>Math.max(0,Math.min(content().length,Math.trunc(offset)));
      this.methods.select=(anchor,cursor)=>{
        const start=clamp(anchor),end=clamp(cursor);
        this.set('selectionStart',Math.min(start,end),true);
        this.set('selectionEnd',Math.max(start,end),true);
        this.set('cursorPosition',end,true);
        this.selectionPending=true;
        runtime.invalidate();
      };
      this.methods.selectAll=()=>this.methods.select(0,content().length);
      this.methods.deselect=()=>this.methods.select(this.get('cursorPosition')||0,this.get('cursorPosition')||0);
      this.methods.insert=(position,text)=>{
        const at=clamp(position);
        this.set('text',content().slice(0,at)+text+content().slice(at));
        this.methods.select(at+String(text).length,at+String(text).length);
      };
      this.methods.clear=()=>{this.set('text','');this.methods.select(0,0);};
    }
    this.methods.forceActiveFocus = () => {
      runtime.window?.get('activeFocusItem')?.$node?.set('activeFocus',false);
      runtime.window?.set('activeFocusItem',this.proxy);this.set('activeFocus',true);
      if(this.element){this.element.tabIndex=-1;(this.editor??this.element).focus({preventScroll:true});}
    };
    this.methods.mapToItem = (target,x,y) => runtime.mapPoint(this,target?.$node,x,y);
    this.methods.mapFromItem = (target,x,y) => runtime.mapPoint(target?.$node,this,x,y);
    this.methods.open = () => { this.event('aboutToShow')();this.set('visible',true); this.set('opened',true); this.event('opened')(); };
    this.methods.close = () => { this.set('visible',false); this.set('opened',false); this.event('closed')(); };
    this.methods.show = this.methods.open;
    this.methods.hide = this.methods.close;
    this.methods.raise = () => this.element?.focus();
    this.methods.positionViewAtIndex = (index,mode) => {
      if(this.viewport)this.viewport.position(index,mode);
      else this.delegateNodes?.[index]?.element?.scrollIntoView({block:'nearest'});
    };
    this.methods.positionViewAtBeginning=()=>{this.set('contentX',0);this.set('contentY',0);};
    this.methods.positionViewAtEnd=()=>{this.set('contentY',Math.max(0,(this.get('contentHeight')||0)-(this.get('height')||0)));};
    this.methods.itemAtIndex = index => (this.viewport?this.viewport.items.get(index):this.delegateNodes?.[index])?.proxy ?? null;
    this.methods.indexAt=(x,y)=>{
      if(this.viewport){
        const index=this.viewport.rowAt(y),extent=this.viewport.measured.get(index)??this.viewport.estimate;
        const top=this.viewport.offset(index);
        return y>=top&&y<top+extent?index:-1;
      }
      return this.delegateNodes?.findIndex(item=>x>=item.get('x')&&y>=item.get('y')&&x<item.get('x')+item.get('width')&&y<item.get('y')+item.get('height'))??-1;
    };
    this.methods.forceLayout = () => runtime.invalidate();
    const menuItems=()=>this.children.filter(n=>['MenuItem','AbstractButton','MenuSeparator'].includes(n.type));
    this.methods.itemAt=index=>menuItems()[index]?.proxy??null;
    this.methods.addItem=item=>this.methods.insertItem(this.children.length,item);
    this.methods.addMenu=menu=>{
      const submenu=menu?.$node;if(!submenu)throw new TypeError('Submenu must be a BenUI Menu');
      if(submenu.submenuItem)return submenu.submenuItem.proxy;
      const delegate=this.get('delegate');
      const item=delegate?.createObject?delegate.createObject(this.proxy,{subMenu:menu})?.$node:new Node(runtime,'MenuItem',this);
      item.set('subMenu',menu);runtime.bind(item,'text',()=>submenu.get('title')||'');
      submenu.submenuItem=item;submenu.disposers.push(()=>item.destroy());
      this.methods.addItem(item.proxy);return item.proxy;
    };
    this.methods.insertItem=(index,item)=>{
      const child=item?.$node;if(!child)throw new TypeError('Menu item must be a BenUI object');
      if(child.parent)child.parent.children=child.parent.children.filter(n=>n!==child);
      child.parent=this;this.children.splice(index,0,child);child.set('menu',this.proxy);
      this.set('count',menuItems().length,true);runtime.invalidate();
    };
    this.methods.removeItem=item=>{const child=item?.$node;this.children=this.children.filter(n=>n!==child);if(child)child.parent=null;this.set('count',menuItems().length,true);};
    this.methods.takeItem=index=>{const item=this.methods.itemAt(index);if(item)this.methods.removeItem(item);return item;};
    this.methods.insertMenu=(index,menu)=>{const item=this.methods.addMenu(menu);this.methods.removeItem(item);this.methods.insertItem(index,item);return item;};
    this.methods.removeMenu=menu=>{const item=menu?.$node?.submenuItem;if(item){this.methods.removeItem(item.proxy);item.destroy();menu.$node.submenuItem=null;}};
    this.methods.popup=(parent,x=0,y=0)=>{if(parent?.$node){const point=runtime.mapPoint(parent.$node,this.parent,x,y);this.set('x',point.x);this.set('y',point.y);}this.methods.open();};
    this.methods.setSource = (source,properties={}) => {
      const def=runtime.components.get(String(source).split('/').at(-1).replace(/\.benui$/,''));
      if(!def)throw new Error(`Unpackaged BenUI component: ${source}`);
      this.set('sourceComponent',runtime.template(def.file,def.index,runtime.globals));
      runtime.flush();for(const [k,v]of Object.entries(properties))this.loadedItem?.set(k,v);
    };
    this.methods.requestActivate = () => this.element?.focus();
    this.methods.showFullScreen = () => this.element?.requestFullscreen();
    this.methods.showNormal = () => { if (globalThis.document?.fullscreenElement) document.exitFullscreen(); this.set('visibility',2); this.set('visible',true); };
    this.methods.showMaximized = () => { this.set('visibility',4); this.set('visible',true); };
    this.methods.showMinimized = () => { this.set('visibility',3); this.set('visible',false); };
    if (type === 'Timer') {
      this.methods.start = () => this.set('running',true);
      this.methods.stop = () => this.set('running',false);
      this.methods.restart = () => { this.stopTimer(); this.set('running',true); runtime.invalidate(); };
    }
    if(type==='ListModel'){
      this.rows=[];
      const changed=()=>{this.modelRevision=(this.modelRevision||0)+1;this.set('count',this.rows.length,true);runtime.invalidate();};
      this.methods.append=value=>{this.rows.push(value);changed();};
      this.methods.insert=(index,value)=>{this.rows.splice(index,0,value);changed();};
      this.methods.remove=(index,count=1)=>{this.rows.splice(index,count);changed();};
      this.methods.clear=()=>{this.rows=[];changed();};
      this.methods.get=index=>this.rows[index];
      this.methods.set=(index,value)=>{this.rows[index]=value;changed();};
      this.methods.setProperty=(index,key,value)=>{this.rows[index][key]=value;changed();};
      this.methods.move=(from,to,count=1)=>{const items=this.rows.splice(from,count);this.rows.splice(to,0,...items);changed();};
    }
    if(type==='StackView'){
      this.stack=[];
      const refresh=()=>{
        this.stack.forEach((item,index)=>{item.set('visible',index===this.stack.length-1);item.set('StackView.index',index,true);item.set('StackView.view',this.proxy,true);});
        this.set('depth',this.stack.length,true);this.set('currentItem',this.stack.at(-1)?.proxy??null,true);
      };
      const make=(component,properties={})=>{
        let item;
        if(component?.createObject)item=component.createObject(this.proxy,properties)?.$node;
        else if(component?.$node)item=component.$node;
        else if(typeof component==='string'){
          const def=runtime.components.get(component.split('/').at(-1).replace(/\.benui$/,''));
          if(def)item=runtime.construct(def.file,def.index,this,runtime.globals,{});
        }
        if(!item)throw new TypeError('StackView requires a packaged Component or Item');
        if(item.parent!==this){if(item.parent)item.parent.children=item.parent.children.filter(n=>n!==item);item.parent=this;this.children.push(item);}
        for(const[k,v]of Object.entries(properties))item.set(k,v);
        return item;
      };
      this.methods.push=(component,properties={})=>{const item=make(component,properties);this.stack.push(item);refresh();return item.proxy;};
      this.methods.pop=target=>{
        if(this.stack.length<=1)return null;
        const count=target===null?this.stack.length-1:target?.$node?Math.max(0,this.stack.length-1-this.stack.indexOf(target.$node)):1;
        for(let i=0;i<count;i++)this.stack.pop()?.destroy();refresh();return this.stack.at(-1)?.proxy??null;
      };
      this.methods.clear=()=>{this.stack.splice(0).forEach(n=>n.destroy());refresh();};
      this.methods.replace=(component,properties={})=>{this.stack.pop()?.destroy();return this.methods.push(component,properties);};
      this.methods.get=index=>this.stack[index]?.proxy??null;
      this.methods.find=predicate=>this.stack.map(n=>n.proxy).find(predicate)??null;
    }
  }
  event(name) {
    if (!this.signals.has(name)) this.signals.set(name,signal(error=>this.runtime.report(error,`${this.type}.${name}`)));
    return this.signals.get(name);
  }
  group(prefix) {
    if (!this.groups.has(prefix)) this.groups.set(prefix,new Proxy({}, {
      get:(_,key) => {
        if (prefix === 'Window' && key === 'window') return this.runtime.window?.proxy ?? null;
        if(prefix==='Window')return this.runtime.globals.names.Window?.[key];
        if(prefix==='palette')return this.get(`${prefix}.${key}`)??this.parent?.proxy.palette?.[key]??this.runtime.palette?.[key];
        return this.get(`${prefix}.${key}`) ?? this.values.get(prefix)?.[key];
      },
      set:(_,key,value) => { this.set(`${prefix}.${key}`,value); return true; },
    }));
    return this.groups.get(prefix);
  }
  get(key) {
    const reader=this.runtime.measuring;
    if(reader && reader!==this && !this.runtime.collector) {
      this.geometryReaders??=new Map();
      let readers=this.geometryReaders.get(key);
      if(!readers)this.geometryReaders.set(key,readers=new Set());
      readers.add(reader);
      reader.geometrySources.add(readers);
    }
    if (this.aliases.has(key)) return this.aliases.get(key).get();
    const binding = this.bindings.get(key);
    if (binding?.dirty && !binding.running) this.runtime.evaluate(binding);
    const active = this.runtime.collector;
    if (active) {
      if (!this.dependents.has(key)) this.dependents.set(key,new Set());
      this.dependents.get(key).add(active);
      active.dependencies.push([this,key]);
    }
    if (key === 'width' && !binding && !this.explicitWidth && !this.layoutWidth) return this.get('implicitWidth') || 0;
    if (key === 'height' && !binding && !this.explicitHeight && !this.layoutHeight) return this.get('implicitHeight') || 0;
    if(key.startsWith('font.')&&!binding&&!this.values.has(key)){
      const member=key.slice(5);this.fontReads??=new Set();
      if(this.fontReads.has(key))return this.runtime.applicationFont?.[member];
      this.fontReads.add(key);
      try{const own=this.get('font');return own?.[member]??this.parent?.get(key)??this.runtime.applicationFont?.[member];}
      finally{this.fontReads.delete(key);}
    }
    return this.values.get(key);
  }
  markForPaint(){
    this.paintDirty=true;
    for(let owner=this.parent;owner&&!owner.childPaintDirty;owner=owner.parent){
      owner.childPaintDirty=true;
    }
  }
  set(key,value,preserveBinding = false) {
    if (this.aliases.has(key)) return this.aliases.get(key).set(value);
    if(value?.$binding&&typeof value.$binding==='function'){
      this.runtime.bind(this,key,value.$binding);return this.get(key);
    }
    if (!preserveBinding) {
      this.runtime.removeBinding(this,key);
      if (key === 'width') this.explicitWidth = true;
      if (key === 'height') this.explicitHeight = true;
    }
    else if(key==='width')this.layoutWidth=true;
    else if(key==='height')this.layoutHeight=true;
    if (this.propertyTypes.get(key) === 'color' || key === 'color' || key.endsWith('.color')) {
      const converted = color(value), old = this.values.get(key);
      if (String(converted) === String(old)) return old;
      value = converted;
    }
    const old = this.values.get(key);
    if (Object.is(old,value)) return value;
    this.values.set(key,value);this.markForPaint();
    if(this.alive)this.runtime.geometry.add(this);
    for(const reader of this.geometryReaders?.get(key)??[])this.runtime.geometry.add(reader);
    for (const dependent of [...(this.dependents.get(key) ?? [])]) {
      dependent.dirty = true; this.runtime.dirty.add(dependent);
    }
    const changed=this.signals.get(`${key}Changed`);
    if(changed){
      // An imperative change handler has its own scope. Reading the reply
      // or request counter here must not subscribe the originating binding.
      const collector=this.runtime.collector;
      this.runtime.collector=null;
      try{changed(value);}finally{this.runtime.collector=collector;}
    }
    this.runtime.invalidate();
    return value;
  }
  bounds() {
    this.get('@childrenRevision');
    const nodes = this.children.filter(n => n.visual && n.get('visible'));
    const x = Math.min(0,...nodes.map(n => n.get('x') || 0));
    const y = Math.min(0,...nodes.map(n => n.get('y') || 0));
    return {x,y,width:Math.max(0,...nodes.map(n => (n.get('x') || 0)+(n.get('width') || 0)))-x,height:Math.max(0,...nodes.map(n => (n.get('y') || 0)+(n.get('height') || 0)))-y};
  }
  stopTimer() { clearTimeout(this.timer); this.timer = null; }
  destroy() {
    if (!this.alive) return;
    this.event('destruction')(); this.alive = false; this.stopTimer();
    this.children.slice().forEach(n => n.destroy());
    this.disposers.forEach(fn => fn());
    for(const readers of this.geometrySources??[])readers.delete(this);
    this.runtime.geometry.delete(this);
    this.runtime.polishNodes.delete(this);
    this.runtime.overlays.delete(this);
    this.runtime.effects.delete(this);
    for (const key of this.bindings.keys()) this.runtime.removeBinding(this,key);
    if (this.parent) {this.parent.children = this.parent.children.filter(n => n !== this);this.parent.set('@childrenRevision',(this.parent.get('@childrenRevision')||0)+1,true);}
    this.element?.remove(); this.runtime.nodes.delete(this); this.runtime.invalidate();
  }
}

export class Runtime {
  constructor(globals = {}) {
    this.components = new Map(); this.singletons = {}; this.native = new Map();
    this.nodes = new Set(); this.nextId = 1; this.dirty = new Set();
    this.polishNodes=new Set();
    this.overlays=new Set();
    this.effects=new Set();
    this.failedBindings=new Set();
    this.geometry = new Set();
    this.initializers = []; this.completed = []; this.diagnostics = [];
    this.collector = null; this.scheduled = false; this.flushing = false;
    this.globals = new Scope(null,null,{...Runtime.builtins(),...globals});
    this.onChange = null;
    this.asyncValues=new Map();
  }
  static builtins() {
    return {Math,JSON,Object,Array,String,Number,Boolean,Date,RegExp,Error,TypeError,RangeError,Set,Map,WeakSet,WeakMap,Symbol,ArrayBuffer,DataView,Uint8Array,Uint8ClampedArray,Int8Array,Uint16Array,Int16Array,Uint32Array,Int32Array,Float32Array,Float64Array,parseInt,parseFloat,isNaN,isFinite,NaN,Infinity,undefined,console,encodeURIComponent,decodeURIComponent};
  }
  register(ast) {
    if (ast.version !== 1) throw new Error(`Unsupported BenUI browser AST version: ${ast.version}`);
    const file = {ast,vm:new Interpreter(ast)};
    this.components.set(ast.name,{file,index:ast.root});
    for (const obj of ast.objs) for (const comp of obj.inline_comps) this.components.set(`${ast.name}.${comp.name}`,{file,index:comp.obj,inline:true});
  }
  registerNative(name, factory) { this.native.set(name,factory); }
  readAsync(key,loader){
    let entry=this.asyncValues.get(key);
    if(!entry){
      entry={state:'pending',listeners:new Set()};this.asyncValues.set(key,entry);
      entry.promise=Promise.resolve().then(loader).then(value=>{entry.state='ready';entry.value=value;},error=>{entry.state='error';entry.error=error;}).finally(()=>{
        for(const binding of entry.listeners)if(binding.node.alive){binding.dirty=true;this.dirty.add(binding);}
        this.invalidate();
      });
    }
    if(this.collector)entry.listeners.add(this.collector);
    if(entry.state==='ready')return entry.value;
    if(entry.state==='error')throw entry.error;
    throw new Pending(key,entry.promise);
  }
  seedAsync(key,value){this.asyncValues.set(key,{state:'ready',value,listeners:new Set()});}
  invalidateAsync(prefix=''){
    for(const[key,entry]of this.asyncValues)if(String(key).startsWith(prefix)){
      this.asyncValues.delete(key);
      for(const binding of entry.listeners)if(binding.node.alive){binding.dirty=true;this.dirty.add(binding);}
    }
    this.invalidate();
  }
  async ready(){
    for(let turn=0;turn<100;turn++){
      const pending=[...this.asyncValues.values()].filter(e=>e.state==='pending');
      if(!pending.length)return;
      await Promise.all(pending.map(e=>e.promise));this.flush();
    }
    throw new Error('BenUI services did not settle after 100 dependency rounds');
  }
  registerSingleton(name, factory) {
    const node=new Node(this,'QtObject',null);
    factory(node,this);this.singletons[name]=node.proxy;
    this.globals.names[name]=node.proxy;
    return node;
  }
  singleton(name) {
    if (!Object.hasOwn(this.singletons,name)) {
      const def = this.components.get(name);
      if (!def?.file.ast.singleton) return undefined;
      // Publish before initialization so mutually-referencing singleton methods work.
      const node = this.construct(def.file,def.index,null,this.globals,{},null);
      this.singletons[name] = node.proxy;
      this.initialize();
    }
    return this.singletons[name];
  }
  componentScope(parent,object,file,names = {}) {
    const runtime = this;
    const scope = new Scope(parent,object,names);
    scope.isIdScope=!object;
    const originalOwner = scope.owner.bind(scope);
    scope.owner = name => {
      if(object&&parent?.isIdScope&&Object.hasOwn(parent.names,name))return parent.names;
      if(object&&name==='ApplicationWindow'){
        let window=object.$node;
        while(window&&window.type!=='ApplicationWindow')window=window.parent;
        return {ApplicationWindow:{...runtime.globals.names.ApplicationWindow,window:window?.proxy??null}};
      }
      if(object&&['ListView','GridView','TableView','StackView'].includes(name)){
        let view=object.$node;while(view&&view.type!==name)view=view.parent;
        return {[name]:{...runtime.globals.names[name],view:view?.proxy??null,index:object.$node.get(`${name}.index`)??-1}};
      }
      const owner = originalOwner(name);
      if (owner) return owner;
      const singleton = runtime.singleton(name);
      if (singleton !== undefined) return {[name]:singleton};
      const definition = runtime.components.get(name) ?? runtime.components.get(`${file.ast.name}.${name}`);
      if (definition) return {[name]:runtime.typeEnums(definition)};
      return null;
    };
    return scope;
  }
  typeEnums(def) {
    const out = {};
    for (const e of def.file.ast.objs[def.index].enums) {
      out[e.name] = {};
      e.keys.forEach((key,i) => { out[key] = e.vals[i]; out[e.name][key] = e.vals[i]; });
    }
    return out;
  }
  create(name, properties = {}, parent = null) {
    const def = this.components.get(name);
    if (!def) throw new Error(`Unknown BenUI component: ${name}`);
    let node;
    try { node = this.construct(def.file,def.index,parent,this.globals,{}); }
    catch(error) { this.dispose();this.initializers=[];this.completed=[];throw error; }
    if (!parent) this.window = node;
    this.initialize();
    for (const [key,value] of Object.entries(properties)) node.set(key,value);
    this.flush();
    return node;
  }
  template(file,index,scope) {
    return {file,index,scope,createObject:(parent,props = {}) => {
      const node = this.construct(file,index,parent?.$node ?? null,scope,{});
      this.initialize();
      for (const [k,v] of Object.entries(props)) node.set(k,v);
      this.flush(); return node.proxy;
    }};
  }
  construct(file,index,parent,outer,names = {},into = null,stack = []) {
    const spec = file.ast.objs[index];
    const rawType = spec.type_name;
    const type = rawType.split('.').at(-1);
    const custom = this.components.get(rawType) ?? this.components.get(`${file.ast.name}.${type}`) ?? this.components.get(type);
    let node = into;
    if (custom && !(custom.file === file && custom.index === index) && !stack.includes(custom)) {
      node = this.construct(custom.file,custom.index,parent,custom.inline?outer:this.globals,{},into,[...stack,custom]);
    }
    if (!node) {
      if (!itemTypes.includes(type) && !invisibleTypes.has(type) && !this.native.has(rawType) && !this.native.has(type)) throw new Error(`Unsupported BenUI browser type: ${rawType} (${file.ast.name})`);
      node = new Node(this,type,parent);
      const native = this.native.get(rawType) ?? this.native.get(type);
      if (native) native(node,this);
    }
    const context = this.componentScope(outer,null,file,names);
    for (const imp of file.ast.imports) if (imp.alias_name) context.names[imp.alias_name] = this.globals.get(imp.mod_name) ?? this.globals.names;
    const scope = this.componentScope(context,node.proxy,file);
    if(type==='Component'){
      const template=this.template(file,spec.children[0],scope);
      node.componentTemplate=template;
      node.methods.createObject=template.createObject;
    }
    node.scopes ??= []; node.scopes.push(scope);
    if (spec.id_name) {names[spec.id_name] = node.proxy;node.componentIds??=[];node.componentIds.push(`${file.ast.name}.${spec.id_name}`);}
    for (const p of spec.props) {
      node.propertyTypes.set(p.name,p.ptype);
      if (!node.values.has(p.name)) node.values.set(p.name,p.ptype === 'color' ? color('#000000') : p.ptype === 'bool' ? false : ['int','real','double'].includes(p.ptype) ? 0 : p.ptype === 'string' || p.ptype === 'url' ? '' : null);
    }
    for (const s of spec.signals) {
      delete node.methods[s.name];
      if(!node.propertyTypes.has(s.name))node.values.delete(s.name);
      node.event(s.name);
    }
    for (const method of spec.methods) node.methods[method.name] = file.vm.fn(method.params,method.stmts,-1,scope).bind(node.proxy);
    for (const e of spec.enums) {
      const values = {}; e.keys.forEach((k,i) => { values[k] = e.vals[i]; node.values.set(k,e.vals[i]); });
      node.values.set(e.name,values);
    }
    const deferredChild = ['Repeater','Instantiator','Component'].includes(type);
    for (const child of spec.children) {
      if (deferredChild) {
        if (!node.values.has('delegate')) node.values.set('delegate',this.template(file,child,scope));
      } else this.construct(file,child,node.defaultTarget?.() ?? node,scope,names);
    }
    const valueOf = (kind,expr,obj,objs,key) => {
      if (kind === 'expr') return () => file.vm.expr(expr,scope);
      if (kind === 'obj') {
        if (['delegate','sourceComponent','component'].includes(key) || file.ast.objs[obj].type_name === 'Component') {
          const idx = file.ast.objs[obj].type_name === 'Component' ? file.ast.objs[obj].children[0] : obj;
          const value = this.template(file,idx,scope); return () => value;
        }
        const value = this.construct(file,obj,node.aliases.get(key)?.target?.() ?? node,scope,names).proxy;
        if(['contentItem','background','handle','indicator'].includes(key)){
          // Derived BenUI can replace a visual part before its base binding
          // has run. Exclude that superseded subtree from layout and paint.
          node.parts??=new Map();
          const previous=node.parts.get(key);
          if(previous)previous.visual=false;
          node.parts.set(key,value.$node);
        }
        return () => value;
      }
      if (kind === 'obj_list') {
        const value = objs.map(i => this.construct(file,i,node.aliases.get(key)?.target?.() ?? node,scope,names).proxy);
        return () => value;
      }
      return null;
    };
    for (const p of spec.props) {
      const getter = valueOf(p.init_kind,p.init_expr,p.init_obj,p.init_objs,p.name);
      if (getter) {getter.context=`${file.ast.name}.${spec.id_name||type}.${p.name}`;this.initializers.push(() => this.bind(node,p.name,getter));}
    }
    for (const b of spec.bindings) {
      const key = b.path.join('.');
      const getter = valueOf(b.val_kind,b.expr,b.obj,b.objs,key);
      if (getter) {getter.context=`${file.ast.name}.${spec.id_name||type}.${key}`;this.initializers.push(() => this.bind(node,key,getter));}
    }
    for (const alias of spec.aliases) {
      node.aliases.set(alias.name,{
        target:()=>context.get(alias.target)?.$node,
        get:() => alias.prop ? context.get(alias.target)?.[alias.prop] : context.get(alias.target),
        set:value => { const target = context.get(alias.target); if (!alias.prop) throw new Error(`Cannot assign object alias: ${alias.name}`); target[alias.prop] = value; return value; },
      });
      if(alias.is_default)node.defaultTarget=()=>context.get(alias.target)?.$node;
    }
    const handlers=[...spec.handlers];
    if(type==='Connections')for(const method of spec.methods)if(/^on[A-Z]/.test(method.name))handlers.push({attached:'',sig_name:method.name[2].toLowerCase()+method.name.slice(3),params:method.params,stmts:method.stmts,expr:-1});
    for (const handler of handlers) {
      const fn = file.vm.fn(handler.params,handler.stmts,handler.expr,scope).bind(node.proxy);
      if (handler.attached === 'Component' && handler.sig_name === 'completed') this.completed.push(fn);
      else if (handler.attached === 'Component' && handler.sig_name === 'destruction') node.event('destruction').connect(fn);
      else if (type === 'Connections') {
        this.initializers.push(() => {
          let disconnect;
          this.bind(node,`@connection.${handler.sig_name}`,() => {
            disconnect?.(); const target = node.get('target');
            if (target?.$node) disconnect = target.$node.event(handler.sig_name).connect(fn);
            else if (target?.[handler.sig_name]?.connect) disconnect = target[handler.sig_name].connect(fn);
            return target;
          });
          node.disposers.push(() => disconnect?.());
        });
      } else node.event(handler.attached ? `${handler.attached}.${handler.sig_name}` : handler.sig_name).connect(fn);
    }
    return node;
  }
  bind(node,key,getter) {
    this.removeBinding(node,key);
    const binding = {node,key,getter,dirty:true,running:false,dependencies:[]};
    node.bindings.set(key,binding); this.dirty.add(binding);
    if (key === 'width') node.explicitWidth = true;
    if (key === 'height') node.explicitHeight = true;
    this.invalidate();
  }
  removeBinding(node,key) {
    const old = node.bindings.get(key);
    if (!old) return;
    for (const [owner,prop] of old.dependencies) owner.dependents.get(prop)?.delete(old);
    for(const entry of this.asyncValues.values())entry.listeners.delete(old);
    this.dirty.delete(old); node.bindings.delete(key);
    this.failedBindings.delete(old);
  }
  evaluate(binding) {
    if (!binding.node.alive || binding.running || !binding.dirty) return;
    for (const [owner,prop] of binding.dependencies) owner.dependents.get(prop)?.delete(binding);
    binding.dependencies = []; binding.dirty = false; binding.running = true;
    const collector = this.collector; this.collector = binding;
    try { binding.node.set(binding.key,binding.getter(),true);binding.error=null;this.failedBindings.delete(binding); }
    catch (error) { binding.error=error;this.failedBindings.add(binding); }
    finally { this.collector = collector; binding.running = false; this.dirty.delete(binding); }
  }
  report(error,context) {
    const text = `${context}: ${error.message}`;
    if (!this.diagnostics.some(d => d.message === text)) {
      this.diagnostics.push({message:text,error}); console.error('BenUI',text);
    }
  }
  invalidate() {
    if (this.scheduled || this.flushing) return;
    this.scheduled = true;
    queueMicrotask(() => { this.scheduled = false; this.flush(); });
  }
  initialize(){
    // Singleton creation can recursively drain this same FIFO.
    this.initializerIndex??=0;
    while(this.initializerIndex<this.initializers.length)this.initializers[this.initializerIndex++]();
    this.initializers.length=0;
    this.initializerIndex=0;
  }
  flush() {
    if (this.flushing) return;
    this.flushing = true;
    try {
      let rounds = 0;
      do {
        this.initialize();
        for (const binding of [...this.dirty]) this.evaluate(binding);
        for (const node of [...this.polishNodes]) if(node.alive)this.polish(node);
        // Only objects whose own or referenced geometry changed need layout.
        // Rebuild subscriptions on every pass so hidden pages and replaced
        // delegates release stale anchor targets and wake on visibility.
        if(this.layout)for(const node of [...this.geometry]){
          this.geometry.delete(node);
          if(!node.alive||!node.visual)continue;
          node.geometrySources??=new Set();
          for(const readers of node.geometrySources)readers.delete(node);
          node.geometrySources.clear();
          this.measuring=node;
          try{this.layout(node);}finally{this.measuring=null;}
        }
        if (++rounds > 100) throw new Error('BenUI binding/layout did not converge');
      } while (this.dirty.size || this.initializers.length || (this.layout&&this.geometry.size));
      for(const binding of this.failedBindings)if(!(binding.error instanceof Pending))this.report(binding.error,binding.getter.context||`${binding.node.type}.${binding.key}`);
      this.onChange?.();
      const completed = this.completed.splice(0);
      for (const fn of completed) { try { fn(); } catch (e) { this.report(e,'Component.onCompleted'); } }
    } finally { this.flushing = false; }
    if (this.dirty.size || this.initializers.length || this.completed.length || (this.layout&&this.geometry.size)) this.invalidate();
  }
  polish(node) {
    if(node.type==='Menu'){
      for(const submenu of node.children.slice())if(submenu.type==='Menu'&&!submenu.submenuItem)node.methods.addMenu(submenu.proxy);
      node.set('count',node.children.filter(n=>['MenuItem','AbstractButton','MenuSeparator'].includes(n.type)).length,true);
    }
    if(node.type==='Binding'){
      const target=node.get('target')?.$node,key=node.get('property'),when=node.get('when')!==false;
      if(node.boundTarget!==target||node.boundKey!==key||node.bindingEnabled!==when){
        if(node.boundTarget&&node.boundKey)this.removeBinding(node.boundTarget,node.boundKey);
        node.boundTarget=target;node.boundKey=key;node.bindingEnabled=when;
        if(target&&key&&when)this.bind(target,key,()=>node.get('value'));
      }
    }
    if(node.type==='ListModel'&&!node.listInitialized){
      node.listInitialized=true;
      node.rows=node.children.filter(n=>n.type==='ListElement').map(n=>Object.fromEntries([...n.values.keys()].filter(k=>n.bindings.has(k)).map(k=>[k,n.get(k)])));
      node.set('count',node.rows.length,true);
    }
    if (node.type === 'Timer') {
      if (!node.get('running')) node.stopTimer();
      else if (!node.timer) node.timer = setTimeout(() => {
        node.timer = null;
        if (!node.get('repeat')) node.set('running',false);
        node.event('triggered')(); this.invalidate();
      },Math.max(1,node.get('interval') || 1000));
    }
    if (node.type === 'Settings' && !node.settingsLoaded) {
      node.settingsLoaded = true;
      const key = `benui:${this.appName ?? 'app'}:${node.get('category') ?? ''}`;
      node.settingValues={};
      try {node.settingValues=JSON.parse(globalThis.localStorage?.getItem(key)||'{}');for(const[k,v]of Object.entries(node.settingValues))if(node.propertyTypes.has(k)||node.aliases.has(k))node.set(k,v);}
      catch (e) { this.report(e,'Settings read'); }
      node.settingsKey = key;
      node.methods.sync=() => {
        try { globalThis.localStorage?.setItem(node.settingsKey,JSON.stringify({...node.settingValues,...Object.fromEntries([...node.propertyTypes.keys(),...node.aliases.keys()].map(key=>[key,node.get(key)]))})); }
        catch (e) { this.report(e,'Settings write'); }
      };
      node.methods.value=(key,fallback)=>{node.get('@settingsRevision');return Object.hasOwn(node.settingValues,key)?node.settingValues[key]:fallback;};
      node.methods.setValue=(key,value)=>{node.settingValues[key]=value;node.set('@settingsRevision',(node.get('@settingsRevision')||0)+1,true);node.methods.sync();};
      node.methods.remove=key=>{for(const stored of Object.keys(node.settingValues))if(stored===key||stored.startsWith(key+'/'))delete node.settingValues[stored];node.set('@settingsRevision',(node.get('@settingsRevision')||0)+1,true);node.methods.sync();};
      node.methods.contains=key=>{node.get('@settingsRevision');return Object.hasOwn(node.settingValues,key);};
      for (const key of node.propertyTypes.keys()) node.event(`${key}Changed`).connect(node.methods.sync);
    }
    this.modelPolish(node);
  }
  modelPolish(node) {
    if (node.type === 'Loader') {
      const source = node.get('active') && node.get('sourceComponent');
      const template = source?.$node?.componentTemplate ?? source;
      if (template !== node.loadedTemplate) {
        node.loadedItem?.destroy(); node.loadedTemplate = template;
        node.loadedItem = template?.file ? this.construct(template.file,template.index,node,template.scope,{}) : null;
        node.set('item',node.loadedItem?.proxy ?? null,true);
      }
      return;
    }
    if (!['Repeater','Instantiator','ListView','GridView','TableView','TreeView'].includes(node.type)) return;
    for(const name of ['header','footer']){
      const component=node.get(name);
      const source=component?.$node?.componentTemplate ?? component;
      if(source?.$node)node.set(`${name}Item`,source,true);
      else if(source?.file&&node[`last${name}`]!==source){
        node.get(`${name}Item`)?.$node?.destroy();node[`last${name}`]=source;
        node.set(`${name}Item`,this.construct(source.file,source.index,node,source.scope,{}).proxy,true);
      }
    }
    const model = node.get('model');
    const values = node.type === 'TreeView' ? node.treeRows() : typeof model === 'number' ? {length:Math.max(0,Math.trunc(model))} : Array.isArray(model) ? model : model?.$node?.rows ?? [];
    const delegate = node.get('delegate');
    const template = delegate?.$node?.componentTemplate ?? delegate;
    const count=values.length;
    const revision=model?.$node?.modelRevision;
    const changed=model!==node.lastModel || template!==node.lastDelegate ||
      node.lastModelRevision!==revision || node.lastTreeRevision!==node.treeRevision || node.lastCount!==count;
    // A zero-height view can still be waiting for its parent layout. Measure
    // a single row first so a retained view never eagerly creates thousands.
    const windowed=(node.type==='ListView'&&node.get('orientation')!==1||node.type==='TreeView')&&count>24;
    if(!changed&&!node.viewport&&!windowed)return;
    if(changed||!!node.viewport!==windowed){
      node.lastTreeRevision=node.treeRevision;
      node.lastModelRevision=revision;
      node.lastModel=model;
      node.lastDelegate=template;
      node.lastCount=count;
      node.delegateNodes?.slice().forEach(item=>item.destroy());
      node.delegateNodes=[];
      node.viewport=windowed?new Viewport(node,count):null;
    }
    node.set('count',count,true);
    if(!template?.file)return;
    let start=0,stop=count;
    const viewport=node.viewport;
    if(viewport){
      [start,stop]=viewport.window();
      if(!changed&&start===viewport.first&&stop===viewport.last)return;
      viewport.first=start;viewport.last=stop;
      for(const [index,item] of viewport.items)if(index<start||index>=stop){
        viewport.items.delete(index);
        item.destroy();
      }
      node.delegateNodes=[];
    }
    for(let index=start;index<stop;index++){
      const retained=viewport?.items.get(index);
      if(retained){node.delegateNodes.push(retained);continue;}
      const value=typeof model==='number'?index:values[index];
      const names = {index,modelData:value,model:value};
      if (value && typeof value === 'object') Object.assign(names,value);
      if (node.type==='TreeView') {
        Object.assign(names,{row:index,column:0,treeView:node.proxy,isTreeNode:true,
          model:value.rowData,modelData:value.rowData});
      }
      const parent = node.type === 'Repeater' || node.type === 'Instantiator' ? node.parent : node.flickContent??node;
      const item = this.construct(template.file,template.index,parent,template.scope,names);
      if(node.type==='TreeView') {
        item.values.set('row',index);
        item.values.set('column',0);
        item.values.set('treeView',node.proxy);
        for(const role of ['depth','hasChildren','expanded','isTreeNode'])item.values.set(role,names[role]);
        this.bind(item,'selected',()=>node.get('selectionModel')?.selectedIndexes?.includes(value.key)??false);
        this.bind(item,'current',()=>node.get('selectionModel')?.currentIndex===value.key);
      }
      item.repeaterOwner = node;
      if (['ListView','GridView','TreeView','TableView'].includes(node.type)) {
        item.values.set(node.type,{...this.globals.names[node.type],view:node.proxy,index});
      }
      for (const [key,val] of Object.entries(names)) if (item.values.has(key)) item.set(key,val);
      item.sourceIndex=index;
      viewport?.items.set(index,item);
      node.delegateNodes.push(item);
      if(node.type==='Instantiator')node.event('objectAdded')(index,item.proxy);
    }
    if(node.type==='Repeater'&&node.parent){
      const parent=node.parent,delegates=new Set(node.delegateNodes);
      parent.children=parent.children.filter(child=>!delegates.has(child));
      parent.children.splice(parent.children.indexOf(node)+1,0,...node.delegateNodes);
    }
    node.set('count',values.length,true);
  }
  mapPoint(from,to,x,y) {
    const absolute = node => {
      let x=0,y=0;
      while(node){
        x+=node.get('x')||0;
        y+=node.get('y')||0;
        const parent=node.parent;
        if(parent?.flickContent===node){
          x-=parent.get('contentX');
          y-=parent.get('contentY');
        }
        node=parent;
      }
      return {x,y};
    };
    const a = absolute(from), b = absolute(to); return {x:x+a.x-b.x,y:y+a.y-b.y};
  }
  dispose() { for (const node of [...this.nodes]) node.destroy(); }
}
