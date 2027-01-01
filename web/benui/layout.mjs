import {layoutViewport} from './viewport.mjs';
// Browser layout for retained BenUI objects. Uses the same BenUI anchors and
// positioner properties as native, including implicit sizes and Layout hints.
const number = v => Number.isFinite(Number(v)) ? Number(v) : 0;
const size = (n,key) => number(n.get(key));
const set = (n,key,v) => n.set(key,Math.round(v*1000)/1000,true);
const visibleChildren = n => n.children.filter(c => c.visual && c.get('visible') && !c.get('Layout.ignore'));

export function installLayout(runtime, measure = defaultMeasure) {
  runtime.layout = node => {
    const n = node, type = n.type;
    if(!n.visual)return;
    // Closed menus and inactive pages settle when revealed, before the next
    // paint. Their services/bindings continue to run, but invisible subtrees
    // need no geometry pass on every timer or asynchronous reply.
    for(let ancestor=n;ancestor;ancestor=ancestor.parent)if(!ancestor.get('visible'))return;
    if (['Text','Label','TextInput','TextEdit','TextField','TextArea'].includes(type)) {
      const text = String(n.get('text') ?? n.get('placeholderText') ?? '');
      const font = {size:size(n,'font.pixelSize') || 14,family:n.get('font.family') || 'sans-serif',weight:n.get('font.bold') ? 700 : n.get('font.weight') || 400};
      const width=n.explicitWidth||n.layoutWidth?Math.max(0,size(n,'width')-size(n,'leftPadding')-size(n,'rightPadding')):0,wrap=n.get('wrapMode');
      const signature=JSON.stringify([text,font,width,wrap]);
      if(n.textMetricsSignature!==signature){n.textMetrics=measure(text,font,width,wrap);n.textMetricsSignature=signature;}
      const metrics=n.textMetrics;
      // DOM glyph advances can exceed canvas metrics by a fraction of a CSS pixel.
      const intrinsicWidth = metrics.width > 0 ? Math.ceil(metrics.width) + 1 : 0;
      if (!n.bindings.has('implicitWidth')) set(n,'implicitWidth',intrinsicWidth+size(n,'leftPadding')+size(n,'rightPadding'));
      if (!n.bindings.has('implicitHeight')) set(n,'implicitHeight',metrics.height+size(n,'topPadding')+size(n,'bottomPadding'));
      set(n,'contentWidth',metrics.width); set(n,'contentHeight',metrics.height);
      set(n,'paintedWidth',metrics.width); set(n,'paintedHeight',metrics.height);
    }
    const children = visibleChildren(n.flickContent??n);
    const gap = size(n,'spacing');
    const pad = size(n,'padding');
    const left = n.values.has('leftPadding') && (n.bindings.has('leftPadding') || size(n,'leftPadding')) ? size(n,'leftPadding') : pad;
    const right = n.values.has('rightPadding') && (n.bindings.has('rightPadding') || size(n,'rightPadding')) ? size(n,'rightPadding') : pad;
    const top = n.values.has('topPadding') && (n.bindings.has('topPadding') || size(n,'topPadding')) ? size(n,'topPadding') : pad;
    const bottom = n.values.has('bottomPadding') && (n.bindings.has('bottomPadding') || size(n,'bottomPadding')) ? size(n,'bottomPadding') : pad;
    const w = size(n,'width'), h = size(n,'height');
    const content=n.get('contentItem')?.$node;
    if(content&&!n.flickContent&&!n.pageContent){
      if(!n.bindings.has('implicitWidth'))set(n,'implicitWidth',size(content,'implicitWidth')+left+right);
      if(!n.bindings.has('implicitHeight'))set(n,'implicitHeight',size(content,'implicitHeight')+top+bottom);
    }
    if (!content && (!n.explicitWidth || !n.explicitHeight) && ['Button','ToolButton','RoundButton','AbstractButton','TabButton','CheckBox','RadioButton','Switch','ComboBox'].includes(type)) {
      const model = n.get('model');
      const labels = type === 'ComboBox' && Array.isArray(model)
        ? model.map(entry=>String(n.get('textRole')?entry[n.get('textRole')]:entry))
        : [String(n.get('text')??'')];
      const font = {size:size(n,'font.pixelSize')||14,family:n.get('font.family')||'sans-serif',weight:n.get('font.bold')?700:n.get('font.weight')||400};
      const signature = JSON.stringify([labels,font]);
      if (n.buttonSignature !== signature) {
        n.buttonSignature = signature;
        n.buttonMetrics = labels.map(text=>measure(text,font,0,false));
      }
      const indicator = n.get('indicator')?.$node;
      const extra = type==='ComboBox'?22:indicator?size(indicator,'width')+gap:0;
      if (!n.bindings.has('implicitWidth')) set(n,'implicitWidth',Math.max(0,...n.buttonMetrics.map(m=>m.width))+extra+(left+right||20));
      if (!n.bindings.has('implicitHeight')) set(n,'implicitHeight',Math.max(0,...n.buttonMetrics.map(m=>m.height))+(top+bottom||10));
    }
    if (type === 'SplitView') {
      const horizontal = n.get('orientation') !== 2;
      const axis = horizontal ? 'width' : 'height', cross = horizontal ? 'height' : 'width';
      const dimension = horizontal ? 'Width' : 'Height';
      const panes = children.filter(c => c !== n.get('handle')?.$node && c !== content && c !== n.get('background')?.$node);
      const stretch = panes.find(c => c.get('SplitView.fill'+dimension)) ?? panes.at(-1);
      const clamp = (c, desired) => Math.min(c.get('SplitView.maximum'+dimension) ?? Infinity,
        Math.max(0, size(c,'SplitView.minimum'+dimension), desired));
      const widths = new Map();
      let remaining = size(n,axis) - gap * Math.max(0,panes.length-1);
      for (const pane of panes) {
        if (pane === stretch) continue;
        const preferred = pane.get('SplitView.preferred'+dimension) ?? size(pane,'implicit'+dimension);
        const extent = clamp(pane,preferred);
        widths.set(pane,extent);
        remaining -= extent;
      }
      if (stretch) widths.set(stretch,clamp(stretch,remaining));
      let offset = 0;
      for (const pane of panes) {
        set(pane, horizontal?'x':'y', offset);
        set(pane, horizontal?'y':'x', 0);
        set(pane, axis, widths.get(pane));
        set(pane, cross, size(n,cross));
        offset += widths.get(pane)+gap;
      }
    } else if (type === 'StackLayout') {
      const pages = n.children.filter(c=>c.visual);
      set(n,'count',pages.length);
      pages.forEach((page,index)=>{
        const active = index === n.get('currentIndex');
        page.set('visible',active,true);
        set(page,'StackLayout.index',index);
        page.set('StackLayout.isCurrentItem',active,true);
        if (!active) return;
        for (const [axis,extent] of [['Width',w],['Height',h]]) {
          const preferred = page.get('Layout.fill'+axis) === false
            ? page.get('Layout.preferred'+axis) ?? size(page,'implicit'+axis) : extent;
          set(page,axis.toLowerCase(),Math.max(size(page,'Layout.minimum'+axis),
            Math.min(preferred,page.get('Layout.maximum'+axis) ?? Infinity)));
        }
      });
    } else if (type === 'TabBar') {
      const tabs = children.filter(c=>c.type==='TabButton');
      let offset = left;
      for (const tab of tabs) {
        set(tab,'x',offset);
        set(tab,'y',top);
        if (!tab.explicitHeight) set(tab,'height',Math.max(0,h-top-bottom));
        if (!tab.explicitWidth) set(tab,'width',size(tab,'implicitWidth'));
        offset += size(tab,'width')+gap;
      }
      if (!n.bindings.has('implicitWidth')) set(n,'implicitWidth',offset+right-(tabs.length?gap:0));
      if (!n.bindings.has('implicitHeight')) set(n,'implicitHeight',top+bottom+Math.max(0,...tabs.map(c=>size(c,'implicitHeight'))));
    } else if (type === 'Row' || type === 'Column' || type === 'RowLayout' || type === 'ColumnLayout') {
      const horizontal = type.startsWith('Row');
      const layout = type.endsWith('Layout');
      const axis = horizontal ? 'width' : 'height', cross = horizontal ? 'height' : 'width';
      const implicitAxis = horizontal ? 'implicitWidth' : 'implicitHeight';
      const implicitCross = horizontal ? 'implicitHeight' : 'implicitWidth';
      const before = horizontal ? left : top, after = horizontal ? right : bottom;
      const crossBefore = horizontal ? top : left, crossAfter = horizontal ? bottom : right;
      const extent = size(n,axis)-before-after-gap*Math.max(0,children.length-1);
      const fillKey = horizontal ? 'Layout.fillWidth' : 'Layout.fillHeight';
      const preferredKey = horizontal ? 'Layout.preferredWidth' : 'Layout.preferredHeight';
      const minimumKey = horizontal ? 'Layout.minimumWidth' : 'Layout.minimumHeight';
      const maximumKey = horizontal ? 'Layout.maximumWidth' : 'Layout.maximumHeight';
      const preferred = c => c.values.has(preferredKey) ? size(c,preferredKey) : size(c,implicitAxis) || size(c,axis);
      const margin=(c,side)=>c.get(`Layout.${side}Margin`)??c.get('Layout.margins')??0;
      const mainMargins=c=>horizontal?margin(c,'left')+margin(c,'right'):margin(c,'top')+margin(c,'bottom');
      const crossMargins=c=>horizontal?margin(c,'top')+margin(c,'bottom'):margin(c,'left')+margin(c,'right');
      const crossPreferred=c=>c.get(horizontal?'Layout.preferredHeight':'Layout.preferredWidth')??(c[horizontal?'explicitHeight':'explicitWidth']?size(c,cross):size(c,implicitCross));
      const fills = layout ? children.filter(c => c.get(fillKey)) : [];
      const fixed = children.filter(c => !fills.includes(c)).reduce((a,c) => a+(layout ? preferred(c) : size(c,axis)),0);
      const remaining = Math.max(0,extent-fixed-(layout?children.reduce((a,c)=>a+mainMargins(c),0):0));
      const weight = fills.reduce((a,c) => a+Math.max(1,preferred(c)),0);
      let position = before;
      for (const c of children) {
        if(layout)position+=margin(c,horizontal?'left':'top');
        if (layout) {
          const desired = fills.includes(c) ? remaining*Math.max(1,preferred(c))/weight : preferred(c);
          set(c,axis,Math.min(c.get(maximumKey) ?? Infinity,Math.max(size(c,minimumKey),desired)));
          const crossFill = c.get(horizontal ? 'Layout.fillHeight' : 'Layout.fillWidth');
          const desiredCross=crossFill?Math.max(0,size(n,cross)-crossBefore-crossAfter-crossMargins(c)):crossPreferred(c);
          const crossMinimum=c.get(horizontal?'Layout.minimumHeight':'Layout.minimumWidth')??0;
          const crossMaximum=c.get(horizontal?'Layout.maximumHeight':'Layout.maximumWidth')??Infinity;
          set(c,cross,Math.min(crossMaximum,Math.max(crossMinimum,desiredCross)));
        }
        set(c,horizontal ? 'x' : 'y',position);
        if (layout) {
          const alignment = size(c,'Layout.alignment');
          const crossExtent = size(n,cross)-crossBefore-crossAfter-crossMargins(c);
          const center = horizontal ? !(alignment & (32|64|256)) : alignment&4;
          const end = horizontal ? alignment&64 : alignment&2;
          set(c,horizontal ? 'y' : 'x',crossBefore+margin(c,horizontal?'top':'left')+(center ? (crossExtent-size(c,cross))/2 : end ? crossExtent-size(c,cross) : 0));
        }
        position += size(c,axis)+gap;
        if(layout)position+=margin(c,horizontal?'right':'bottom');
      }
      if (!n.bindings.has(implicitAxis)) set(n,implicitAxis,layout?before+after+children.reduce((a,c)=>a+preferred(c)+mainMargins(c),0)+gap*Math.max(0,children.length-1):Math.max(before,position-(children.length ? gap : 0))+after);
      if (!n.bindings.has(implicitCross)) set(n,implicitCross,Math.max(0,...children.map(c=>layout?crossPreferred(c)+crossMargins(c):size(c,cross)))+crossBefore+crossAfter);
    } else if (type === 'Grid' || type === 'GridLayout' || type === 'GridView') {
      const columns = Math.max(1,size(n,'columns') || Math.floor(w/(size(n,'cellWidth') || 150)));
      const sx = n.get('columnSpacing') ?? gap, sy = n.get('rowSpacing') ?? gap;
      const cw = size(n,'cellWidth') || Math.max(0,(w-left-right-sx*(columns-1))/columns);
      let y=top,rowHeight=0;
      children.forEach((c,i) => {
        if (i && i%columns===0) { y+=rowHeight+sy; rowHeight=0; }
        set(c,'x',left+(i%columns)*(cw+sx)); set(c,'y',y);
        if (type !== 'Grid' || c.get('Layout.fillWidth')) set(c,'width',cw);
        rowHeight=Math.max(rowHeight,size(n,'cellHeight') || size(c,'height'));
      });
      set(n,'contentHeight',y+rowHeight+bottom);
      if (!n.bindings.has('implicitHeight')) set(n,'implicitHeight',y+rowHeight+bottom);
    } else if (type === 'Flow') {
      let x=left,y=top,rowHeight=0;
      for (const c of children) {
        const cw=size(c,'width'),ch=size(c,'height');
        if (x>left && x+cw>w-right) { x=left; y+=rowHeight+gap; rowHeight=0; }
        set(c,'x',x); set(c,'y',y); x+=cw+gap; rowHeight=Math.max(rowHeight,ch);
      }
      if (!n.bindings.has('implicitHeight')) set(n,'implicitHeight',y+rowHeight+bottom);
    } else if (type === 'ListView'&&n.viewport) {
      layoutViewport(n,set,size,gap);
    } else if (type === 'TreeView') {
      const rowHeight=n.get('rowHeightProvider'),columnWidth=n.get('columnWidthProvider');
      let y=0;
      for (const item of n.delegateNodes??[]) {
        const row=item.sourceIndex;
        const extent=typeof rowHeight==='function'?rowHeight(row):size(item,'implicitHeight');
        if(!n.viewport)set(item,'y',y);
        set(item,'height',extent);
        if(!item.explicitWidth)set(item,'width',typeof columnWidth==='function'?columnWidth(0):w);
        y+=extent+size(n,'rowSpacing');
      }
      if(n.viewport)layoutViewport(n,set,size,size(n,'rowSpacing'));
      else if(!n.bindings.has('contentHeight'))set(n,'contentHeight',Math.max(0,y-size(n,'rowSpacing')));
      if(!n.bindings.has('contentWidth'))set(n,'contentWidth',w);
    } else if (type === 'ListView') {
      const horizontal = n.get('orientation') === 1;
      const header=n.get('headerItem')?.$node,footer=n.get('footerItem')?.$node;
      let position=horizontal?size(n,'leftMargin'):size(n,'topMargin');
      if(header){set(header,horizontal?'x':'y',position);position+=size(header,horizontal?'width':'height');}
      for (const c of n.delegateNodes ?? []) { set(c,horizontal?'x':'y',position); position+=size(c,horizontal?'width':'height')+gap; }
      if(footer){set(footer,horizontal?'x':'y',position);position+=size(footer,horizontal?'width':'height');}
      set(n,horizontal?'contentWidth':'contentHeight',Math.max(0,position-gap));
    }
    for (const c of n.children) {
      if (n.get('background') === c.proxy) {
        // A control supplies only unspecified background geometry. Writing a
        // default before applying explicit anchors causes endless change signals
        // even when each pass finishes at the same rectangle.
        const fill=c.get('anchors.fill') || c.get('anchors.centerIn');
        const anchoredX=fill || c.get('anchors.left') || c.get('anchors.right') || c.get('anchors.horizontalCenter');
        const anchoredY=fill || c.get('anchors.top') || c.get('anchors.bottom') || c.get('anchors.verticalCenter');
        if(!anchoredX && !c.bindings.has('x'))set(c,'x',0);
        if(!anchoredY && !c.bindings.has('y'))set(c,'y',0);
        if(!anchoredX && !c.explicitWidth)set(c,'width',w);
        if(!anchoredY && !c.explicitHeight)set(c,'height',h);
      }
      if(type==='ScrollBar'&&content===c){
        const vertical=n.get('orientation')!==1;
        const trackWidth=Math.max(0,w-left-right),trackHeight=Math.max(0,h-top-bottom);
        const extent=size(n,'visualSize'),position=size(n,'visualPosition');
        set(c,'x',left+(vertical?0:trackWidth*position));
        set(c,'y',top+(vertical?trackHeight*position:0));
        set(c,'width',trackWidth*(vertical?1:extent));
        set(c,'height',trackHeight*(vertical?extent:1));
      }else if (n.get('contentItem') === c.proxy && !n.flickContent&&!n.pageContent) { set(c,'x',left);set(c,'y',top);set(c,'width',Math.max(0,w-left-right));set(c,'height',Math.max(0,h-top-bottom)); }
      applyAnchors(c);
    }
    if(n.flickContent){set(n.flickContent,'width',size(n,'contentWidth')||w);set(n.flickContent,'height',size(n,'contentHeight')||h);}
    if(n.pageContent){
      const header=n.get('header')?.$node,footer=n.get('footer')?.$node,menu=n.get('menuBar')?.$node;
      const mh=menu&&menu.get('visible')?size(menu,'height'):0;
      const hh=header&&header.get('visible')?size(header,'height'):0;
      const fh=footer&&footer.get('visible')?size(footer,'height'):0;
      if(menu){set(menu,'x',0);set(menu,'y',0);set(menu,'width',w);}
      if(header){set(header,'x',0);set(header,'y',mh);set(header,'width',w);}
      if(footer){set(footer,'x',0);set(footer,'y',h-fh);set(footer,'width',w);}
      set(n.pageContent,'x',left);set(n.pageContent,'y',top+mh+hh);
      set(n.pageContent,'width',Math.max(0,w-left-right));set(n.pageContent,'height',Math.max(0,h-top-bottom-mh-hh-fh));
    }
    if (type === 'Loader' && n.loadedItem) {
      if (n.explicitWidth) set(n.loadedItem,'width',w); else set(n,'implicitWidth',size(n.loadedItem,'width'));
      if (n.explicitHeight) set(n.loadedItem,'height',h); else set(n,'implicitHeight',size(n.loadedItem,'height'));
    }
    if(type==='StackView')for(const item of n.stack??[]){set(item,'x',0);set(item,'y',0);set(item,'width',w);set(item,'height',h);}
    set(n,'availableWidth',Math.max(0,w-left-right)); set(n,'availableHeight',Math.max(0,h-top-bottom));
  };
}

function edge(owner,value) {
  if (!value) return null;
  if (!value.node) return null;
  const target=value.node, local=target===owner.parent;
  const x=local?0:size(target,'x'),y=local?0:size(target,'y');
  switch (value.edge) {
    case 'left': return x;case 'right': return x+size(target,'width');
    case 'top': return y;case 'bottom': return y+size(target,'height');
    case 'horizontalCenter': return x+size(target,'width')/2;
    case 'verticalCenter': return y+size(target,'height')/2;
    case 'baseline': return y+size(target,'height')*.8;
  }
  return null;
}

function applyAnchors(n) {
  const margin = size(n,'anchors.margins');
  const m = direction => n.get(`anchors.${direction}Margin`) ?? margin;
  const fill=n.get('anchors.fill')?.$node;
  if (fill) {
    set(n,'x',(fill===n.parent?0:size(fill,'x'))+m('left'));
    set(n,'y',(fill===n.parent?0:size(fill,'y'))+m('top'));
    set(n,'width',Math.max(0,size(fill,'width')-m('left')-m('right')));
    set(n,'height',Math.max(0,size(fill,'height')-m('top')-m('bottom')));
  }
  const center=n.get('anchors.centerIn')?.$node;
  if (center) {
    set(n,'x',(center===n.parent?0:size(center,'x'))+(size(center,'width')-size(n,'width'))/2+size(n,'anchors.horizontalCenterOffset'));
    set(n,'y',(center===n.parent?0:size(center,'y'))+(size(center,'height')-size(n,'height'))/2+size(n,'anchors.verticalCenterOffset'));
  }
  const l=edge(n,n.get('anchors.left')),r=edge(n,n.get('anchors.right'));
  const t=edge(n,n.get('anchors.top')),b=edge(n,n.get('anchors.bottom'));
  const hc=edge(n,n.get('anchors.horizontalCenter')),vc=edge(n,n.get('anchors.verticalCenter'));
  if (l!==null && r!==null) set(n,'width',Math.max(0,r-l-m('left')-m('right')));
  if (t!==null && b!==null) set(n,'height',Math.max(0,b-t-m('top')-m('bottom')));
  if (l!==null) set(n,'x',l+m('left'));
  else if (r!==null) set(n,'x',r-size(n,'width')-m('right'));
  else if (hc!==null) set(n,'x',hc-size(n,'width')/2+size(n,'anchors.horizontalCenterOffset'));
  if (t!==null) set(n,'y',t+m('top'));
  else if (b!==null) set(n,'y',b-size(n,'height')-m('bottom'));
  else if (vc!==null) set(n,'y',vc-size(n,'height')/2+size(n,'anchors.verticalCenterOffset'));
}

function defaultMeasure(text,font,width,wrap) {
  // Callers outside a browser must supply the same font metrics used by their
  // renderer. Never fabricate text widths for a layout acceptance check.
  if (!globalThis.document) throw new Error('BenUI text layout requires a font-metrics provider');
  const canvas=defaultMeasure.canvas ??= document.createElement('canvas');
  const ctx=canvas.getContext('2d'); ctx.font=`${font.weight} ${font.size}px ${font.family}`;
  const lines=[];
  for(const paragraph of text.split('\n')){
    if(!wrap||width<=0){lines.push(paragraph);continue;}
    let line='';
    for(const part of paragraph.split(/(\s+)/)){
      if(line&&ctx.measureText(line+part).width>width){lines.push(line.trimEnd());line=part.trimStart();}
      else line+=part;
      if(wrap===3)while(ctx.measureText(line).width>width&&line.length>1){
        let end=1;while(end<line.length&&ctx.measureText(line.slice(0,end+1)).width<=width)end++;
        lines.push(line.slice(0,end));line=line.slice(end);
      }
    }
    lines.push(line);
  }
  const measured=Math.max(0,...lines.map(line=>ctx.measureText(line).width));
  return {width:wrap&&width>0?Math.min(measured,width):measured,height:font.size*1.25*Math.max(1,lines.length)};
}
