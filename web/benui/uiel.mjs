// Consume the complete native ui.UiTree scene exported by ui_web_scene.ben.
// Views, geometry, styling, actions and hit targets come from the native tree;
// this adapter never constructs application-specific replacement components.
import {Runtime, Node} from './core.mjs';
import {DOMRenderer} from './dom.mjs';
import {Color} from './platform.mjs';

const types = {
  box:'Item',rectangle:'Rectangle',window:'Window',row:'Item',column:'Item',
  center:'Item',flow:'Item',grid:'Item',gridview:'Item',listview:'Item',stack:'Item',
  card:'Item',group:'Item',scroll:'Item',split:'Item',split_handle:'Item',spacer:'Item',
  label:'Label',wrap_label:'Label',button:'Button',tool_button:'ToolButton',
  menu_item:'MenuItem',tab_button:'TabButton',tabbar:'Item',menubar:'Item',
  checkbox:'CheckBox',switch:'Switch',radio:'RadioButton',slider:'Slider',
  combobox:'ComboBox',textfield:'TextField',textarea:'TextArea',image:'Image',
  divider:'Rectangle',progress:'ProgressBar',busy:'BusyIndicator',
  tooltip:'Item',popup:'Item',dialog:'Item',sheet:'Item',mouse_area:'MouseArea',
};
const rgba = c => new Color(c.r/255,c.g/255,c.b/255,c.a/255);
const iconSource = node => node.kind==='label'&&node.text.startsWith('@icon:')?`image://icon/${node.text.slice(6)}`:null;
const typeOf = node => iconSource(node)?'Rectangle':types[node.kind];

export class UiTreeRenderer {
  constructor(host, {onEvent = () => {}, resolveImage, name='BenUI'} = {}) {
    this.runtime = new Runtime();
    this.renderer = new DOMRenderer(this.runtime,host,{name,resolveImage});
    // The native layout engine has already measured and placed every node.
    // Reflowing it with a second browser layout would recreate the divergence.
    this.runtime.layout = null;
    this.host = host;
    this.onEvent = onEvent;
    this.nodes = new Map();
    this.listeners = [];
    this.runtime.onChange=()=>{this.renderer.paint();for(const node of this.nodes.values())this.decorate(node);};
    this.renderer.observer.disconnect();
    this.resizeObserver=new ResizeObserver(entries=>{
      const rect=entries[0]?.contentRect;
      if(rect)this.onEvent({kind:'resize',width:rect.width,height:rect.height});
    });
    this.resizeObserver.observe(host);
    for (const kind of ['click','dblclick','contextmenu','input','change','focusin','wheel','keydown','keyup']) {
      const listener = event => this.event(kind,event);
      // The underlying Switch control consumes clicks to update its local state.
      // Forward the original scene action before that local gesture is consumed.
      host.addEventListener(kind,listener,{passive:kind!=='wheel',capture:kind==='click'});
      this.listeners.push([kind,listener]);
    }
  }

  update(scene) {
    if (scene.schema!=='benui.ui-tree' || scene.version!==1) throw new Error('Unsupported BenUI UiTree scene version');
    const source = new Map(scene.nodes.map(node=>[node.id,node]));
    this.theme=scene.theme;
    if (!scene.nodes.length) { this.runtime.dispose();this.host.replaceChildren();this.nodes.clear();return; }
    for (const node of scene.nodes) {
      if (!typeOf(node)) throw new Error(`Unsupported portable BenUI node: ${node.kind}`);
      if (node.surface_ptr) throw new Error('Native image pointers are not browser resources');
    }
    const wanted = new Set(source.keys());
    for (const [id,node] of this.nodes) if (!wanted.has(id)) { node.destroy();this.nodes.delete(id); }
    const visit = (wire,parent) => {
      let node = this.nodes.get(wire.id);
      if(node&&!node.alive){this.nodes.delete(wire.id);node=null;}
      if (node && node.type!==typeOf(wire)) { node.destroy();this.nodes.delete(wire.id);node=null; }
      if (!node) { node=new Node(this.runtime,typeOf(wire),parent);this.nodes.set(wire.id,node); }
      if (node.parent!==parent) {
        if (node.parent) node.parent.children=node.parent.children.filter(n=>n!==node);
        node.parent=parent;if(parent)parent.children.push(node);
      }
      node.wire=wire;
      const p=parent?.wire?.rect ?? {x:0,y:0};
      const parentBorder=parent?.wire?.border.a?parent.wire.border_width:0;
      const put=(key,value)=>node.set(key,value,true);
      put('x',wire.rect.x-p.x-parentBorder);put('y',wire.rect.y-p.y-parentBorder);
      put('width',wire.rect.w);put('height',wire.rect.h);node.explicitWidth=true;node.explicitHeight=true;
      put('visible',wire.visible);put('enabled',wire.enabled);put('opacity',wire.opacity/255);
      put('propagateComposedEvents',true);
      put('text',wire.redacted?'':wire.kind==='wrap_label'&&wire.text_lines?.length?wire.text_lines.join('\n'):wire.text);put('placeholderText',wire.placeholder);
      for(const [side,key]of [['left','pad_left'],['right','pad_right'],['top','pad_top'],['bottom','pad_bottom']])put(`${side}Padding`,wire[key]>=0?wire[key]:wire.padding);
      put('objectName',wire.node_key);put('z',wire.z_index);put('radius',wire.radius);
      put('color',rgba(wire.fg));put('font.family',wire.font_family||'Inter');
      put('font.pixelSize',wire.font_size);put('font.bold',wire.bold);
      put('font.weight',wire.font_weight||400);put('font.italic',wire.italic);
      put('checked',wire.checked);put('value',wire.value);put('from',wire.min_val);put('to',wire.max_val);put('stepSize',wire.step_val);
      put('currentIndex',wire.value);put('model',wire.items);
      put('fillMode',wire.fill_mode);if(wire.kind==='image'||iconSource(wire))put('source',iconSource(wire)||wire.text);
      put('wrapMode',wire.kind==='wrap_label'?1:0);put('elide',wire.kind==='wrap_label'?3:wire.elide==='right'?1:3);
      put('clip',wire.overflow_hidden);
      const align=wire.align_h||({0:'left',1:'center',2:'right'}[wire.align]);
      put('horizontalAlignment',align==='center'?4:align==='right'?2:1);
      for (const id of wire.children) {
        const child=source.get(id);if(!child)throw new Error(`Missing BenUI scene child: ${id}`);
        visit(child,node);
      }
      return node;
    };
    this.root = visit(scene.nodes[0],null);
    this.renderer.root=this.root;this.runtime.window=this.root;
    this.runtime.flush();this.renderer.paint();
    for (const node of this.nodes.values()) this.decorate(node);
  }

  decorate(node) {
    const n=node.wire,el=node.element;if(!el)return;
    const style=el.style;
    if(n.rect.w<=0||n.rect.h<=0)style.display='none';
    style.background=n.bg.a?String(rgba(n.bg)):'transparent';
    if(n.bg.a&&n.bg_end.a)style.background=`linear-gradient(${n.grad_vertical?'180':'90'}deg,${rgba(n.bg)},${rgba(n.bg_end)})`;
    style.border=n.border.a?`${n.border_width}px solid ${rgba(n.border)}`:'none';
    style.color=String(rgba(n.fg));style.lineHeight=n.line_height?`${n.line_height}px`:'normal';
    style.fontWeight=String(n.font_weight|| (n.bold?700:400));
    style.letterSpacing=`${n.letter_spacing}px`;style.textDecoration=[n.underline?'underline':'',n.strikeout?'line-through':''].filter(Boolean).join(' ')||'none';
    if(n.kind==='wrap_label') {
      style.overflowWrap='anywhere';
      if(n.text_lines?.length){style.whiteSpace='pre';style.overflowWrap='normal';}
      style.lineHeight=`${n.measured_line_height||n.line_height||n.font_size*1.25}px`;
    }
    if(n.kind==='image')style.overflow='hidden';
    if(n.mono)style.fontFamily=n.font_family||'monospace';
    if(iconSource(n)) {
      const resource=this.renderer.imageURL(iconSource(n));
      style.background=String(rgba(n.fg));
      style.maskImage=resource?`url("${resource.replaceAll('"','%22')}")`:'none';
      style.maskSize='contain';style.maskRepeat='no-repeat';style.maskPosition='center';
      // Icons are a platform resource reference, never displayed marker text.
      el.setAttribute('aria-hidden','true');
    }
    if(node.editor) {
      node.editor.style.paddingTop=`${n.pad_top>=0?n.pad_top:n.padding}px`;
      node.editor.style.paddingBottom=`${n.pad_bottom>=0?n.pad_bottom:n.padding}px`;
    }
    if(n.action){el.dataset.action=n.action;style.pointerEvents='auto';style.cursor='pointer';}else delete el.dataset.action;
    el.dataset.sceneId=n.id;
    if(n.kind==='progress') {
      el.setAttribute('role','progressbar');el.setAttribute('aria-valuemin','0');el.setAttribute('aria-valuemax','100');el.setAttribute('aria-valuenow',n.value);
      style.background=`linear-gradient(to right,${rgba(n.fg)} ${n.value}%,${rgba(n.bg)} ${n.value}%)`;
    }
    if(['switch','checkbox','radio'].includes(n.kind)) {
      const checked=!!node.get('checked');
      const track=document.createElement('span'),label=document.createElement('span');
      const switchControl=n.kind==='switch';
      const width=switchControl?36:18,height=switchControl?20:18;
      const accent=rgba(this.theme.accent);
      track.style.cssText=`position:absolute;left:0;top:50%;transform:translateY(-50%);width:${width}px;height:${height}px;border-radius:${switchControl||n.kind==='radio'?height/2:5}px;box-sizing:border-box;`;
      track.style.background=checked?String(accent):switchControl?'#3a3a3e':'#2e3034';
      track.style.border=checked?'none':'1px solid #60646c';
      if(switchControl||checked){
        const thumb=document.createElement('span');
        thumb.style.cssText=switchControl?`position:absolute;width:16px;height:16px;top:2px;left:${checked?18:2}px;border-radius:50%;background:#fff;box-shadow:0 1px 2px #0004;`:n.kind==='radio'?'position:absolute;inset:5px;border-radius:50%;background:white;':'position:absolute;left:5px;top:2px;width:6px;height:10px;border:solid white;border-width:0 2px 2px 0;transform:rotate(45deg);';
        track.append(thumb);
      }
      label.textContent=n.text;
      label.style.cssText=`position:absolute;left:${switchControl?44:26}px;right:0;top:50%;transform:translateY(-50%);text-align:left;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;`;
      // Repainting replaces these spans. Keep the control as the pointer
      // target from press through release, even when the label is clicked.
      track.style.pointerEvents=label.style.pointerEvents="none";
      el.replaceChildren(track,label);el.setAttribute('role',n.kind);el.setAttribute('aria-checked',String(checked));
    }
    if(n.kind==='scroll') {
      style.overflow='hidden';
      style.pointerEvents='auto';
      el.setAttribute('role','region');
      el.dataset.scrollOffset=n.value;
      el.dataset.scrollMaximum=n.max_val;
      const inner=n.rect.h-(n.pad_top>=0?n.pad_top:n.padding)-(n.pad_bottom>=0?n.pad_bottom:n.padding);
      const maximum=Math.max(0,n.align-inner);
      el.dataset.scrollMaximum=maximum;
      node.scrollMaximum=maximum;
      let thumb=el.querySelector(':scope > [data-scroll-thumb]');
      if(maximum>0&&inner>20){
        if(!thumb){thumb=document.createElement('span');thumb.dataset.scrollThumb='';el.append(thumb);}
        const height=Math.max(24,Math.floor(inner*inner/n.align));
        const top=4+Math.floor((n.rect.h-8-height)*n.value/maximum);
        thumb.style.cssText=`position:absolute;right:3px;top:${top}px;width:4px;height:${height}px;border-radius:2px;background:rgba(168,172,182,.47);pointer-events:none;z-index:2147483647;`;
      }else thumb?.remove();
    }
  }

  event(kind,event) {
    if(kind==='keydown'||kind==='keyup') {
      const focused=event.target.closest?.('[data-scene-id]');
      const node=focused?this.nodes.get(Number(focused.dataset.sceneId)):null;
      if(node?.wire.redacted)return;
      this.onEvent({kind:'key',phase:kind,key:event.key,code:event.code,repeat:event.repeat,shift:event.shiftKey,ctrl:event.ctrlKey,alt:event.altKey,meta:event.metaKey,id:node?.wire.id??this.root?.wire.id});
      return;
    }
    let element=event.target.closest?.('[data-scene-id]');
    while(element&&this.host.contains(element)) {
      const node=this.nodes.get(Number(element.dataset.sceneId));
      if(!node){element=element.parentElement?.closest('[data-scene-id]');continue;}
      const wire=node.wire;
      if(kind==='focusin'&&!wire.action.startsWith('focus:'))return;
      if(kind==='wheel') {
        if(wire.kind==='scroll') {
          event.preventDefault();
          this.onEvent({kind:'scroll',id:wire.id,x:event.deltaX,y:event.deltaY,mode:event.deltaMode,offset:wire.value,maximum:node.scrollMaximum??0});return;
        }
      } else if(kind==='input'||kind==='change') {
        if(['textfield','textarea','combobox','slider'].includes(wire.kind)) {
          this.onEvent({kind:'input',id:wire.id,action:wire.action,text:wire.redacted?undefined:event.target.value,value:Number(event.target.value),private:wire.redacted});return;
        }
      } else {
        const action=kind==='contextmenu'?wire.right_action:kind==='dblclick'?wire.double_action:wire.action;
        if(action) {
          if(kind==='contextmenu')event.preventDefault();
          this.onEvent({kind:'action',id:wire.id,action,input:kind});return;
        }
      }
      element=element.parentElement?.closest('[data-scene-id]');
    }
  }

  dispose() {
    for(const [kind,listener]of this.listeners)this.host.removeEventListener(kind,listener,kind==='click');
    this.resizeObserver.disconnect();
    this.renderer.dispose();this.nodes.clear();
  }
}
