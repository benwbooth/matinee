// Platform/control services. Application views remain in their original QML.
import {color,fontAvailable} from './platform.mjs';

export function controls(runtime) {
  const invisible=(name,setup)=>runtime.registerNative(name,node=>{node.visual=false;setup(node);});
  runtime.registerNative('TabBar',node=>{
    const tabs=()=>node.children.filter(child=>child.type==='TabButton');
    const refresh=()=>{
      const items=tabs();
      const current=node.get('currentIndex');
      node.set('count',items.length,true);
      node.set('currentItem',items[current]?.proxy??null,true);
      items.forEach((item,index)=>{
        item.set('TabBar.index',index,true);
        item.set('TabBar.tabBar',node.proxy,true);
        item.set('checked',index===current,true);
        if(!item.tabSelection){
          item.tabSelection=item.event('clicked').connect(()=>node.set('currentIndex',tabs().indexOf(item)));
          item.disposers.push(item.tabSelection);
        }
      });
    };
    node.event('currentIndexChanged').connect(refresh);
    node.event('@childrenRevisionChanged').connect(refresh);
    node.methods.itemAt=index=>tabs()[index]?.proxy??null;
    node.methods.setCurrentIndex=index=>node.set('currentIndex',index,true);
    node.methods.insertItem=(index,proxy)=>{
      const item=proxy?.$node;
      if(item?.type!=='TabButton')throw new TypeError('TabBar requires a TabButton');
      const selected=node.get('currentItem');
      if(item.parent&&item.parent!==node) {
        if(item.parent.type==='TabBar')item.parent.methods.takeItem(item.parent.children.filter(child=>child.type==='TabButton').indexOf(item));
        else {
          const parent=item.parent;
          parent.children=parent.children.filter(child=>child!==item);
          parent.set('@childrenRevision',parent.get('@childrenRevision')+1,true);
        }
      }
      node.children=node.children.filter(child=>child!==item);
      const next=tabs()[index];
      item.parent=node;
      node.children.splice(next?node.children.indexOf(next):node.children.length,0,item);
      if(selected)node.set('currentIndex',tabs().indexOf(selected.$node),true);
      else if(node.get('currentIndex')<0)node.set('currentIndex',0,true);
      refresh();
      runtime.invalidate();
    };
    node.methods.addItem=proxy=>node.methods.insertItem(tabs().length,proxy);
    node.methods.moveItem=(from,to)=>{
      const item=node.methods.itemAt(from);
      if(item)node.methods.insertItem(to,item);
    };
    node.methods.takeItem=index=>{
      const item=tabs()[index];
      if(!item)return null;
      node.children=node.children.filter(child=>child!==item);
      item.parent=null;
      item.set('TabBar.index',-1,true);
      item.set('TabBar.tabBar',null,true);
      item.element?.remove();
      item.tabSelection?.();
      delete item.tabSelection;
      const current=node.get('currentIndex');
      node.set('currentIndex',Math.min(current>index?current-1:current,tabs().length-1),true);
      refresh();
      return item.proxy;
    };
    node.methods.removeItem=proxy=>node.methods.takeItem(tabs().indexOf(proxy?.$node))?.destroy();
  });
  for(const name of ['CheckBox','RadioButton','Switch'])runtime.registerNative(name,node=>{
    const indicator=new node.constructor(runtime,'Text',node);
    node.values.set('indicator',indicator.proxy);
    runtime.bind(indicator,'text',()=>name==='RadioButton'?(node.get('checked')?'◉':'○'):(node.get('checked')?'☑':'☐'));
    runtime.bind(indicator,'visible',()=>node.get('indicator')===indicator.proxy);
    runtime.bind(indicator,'y',()=>(node.get('height')-indicator.get('height'))/2);
    runtime.bind(indicator,'x',()=>node.get('leftPadding'));
    runtime.bind(indicator,'color',()=>node.get('palette.buttonText')??runtime.palette.buttonText);
    node.values.set('spacing',6);
  });
  invisible('FontInfo',node=>{
    runtime.bind(node,'family',()=>{const family=node.get('font.family')||node.get('font')?.family||'sans-serif';return fontAvailable(family)?family:fontAvailable('Inter')?'Inter':'sans-serif';});
    runtime.bind(node,'pixelSize',()=>node.get('font.pixelSize')||node.get('font')?.pixelSize||14);
  });
  for(const name of ['FontMetrics','TextMetrics'])invisible(name,node=>{
    const width=text=>{
      const ctx=document.createElement('canvas').getContext('2d');
      ctx.font=`${node.get('font')?.pixelSize||14}px ${node.get('font')?.family||'sans-serif'}`;
      return ctx.measureText(String(text)).width;
    };
    node.methods.advanceWidth=width;
    node.methods.boundingRect=text=>({x:0,y:0,width:width(text),height:(node.get('font')?.pixelSize||14)*1.25});
    runtime.bind(node,'width',()=>width(node.get('text')||''));
    runtime.bind(node,'height',()=>(node.get('font')?.pixelSize||14)*1.25);
    runtime.bind(node,'advanceWidth',()=>width(node.get('text')||''));
  });
  invisible('GlobalMenuBar',node=>{
    node.values.set('available',false);
    node.methods.trigger=id=>node.event('triggered')(id);
  });
  invisible('Instantiator',node=>{
    node.methods.objectAt=index=>node.delegateNodes?.[index]?.proxy??null;
  });
  invisible('FrameAnimation',node=>{
    let frame,last=0;
    node.methods.start=()=>node.set('running',true);
    node.methods.stop=()=>node.set('running',false);
    node.methods.restart=()=>{node.set('running',false);node.set('running',true);};
    const tick=time=>{
      if(!node.alive||!node.get('running'))return;
      node.set('frameTime',last?(time-last)/1000:0);last=time;
      node.event('triggered')();frame=requestAnimationFrame(tick);
    };
    node.event('runningChanged').connect(running=>{
      cancelAnimationFrame(frame);last=0;if(running)frame=requestAnimationFrame(tick);
    });
    node.disposers.push(()=>cancelAnimationFrame(frame));
  });
  invisible('RegularExpressionValidator',node=>{
    node.methods.validate=text=>node.get('regularExpression')?.test(text)??true;
  });
  for(const name of ['IconImage','IconLabel'])runtime.registerNative(name,node=>{
    node.type=name==='IconImage'?'Image':'Text';
    runtime.bind(node,'source',()=>node.get('name')?`image://icon/${node.get('name')}`:node.values.get('source'));
  });
  for(const name of ['Translate','Scale','Rotation'])invisible(name,node=>{
    const apply=()=>{
      const parent=node.parent;if(!parent)return;
      if(name==='Translate'){parent.set('transform.x',node.get('x'));parent.set('transform.y',node.get('y'));}
      if(name==='Scale')parent.set('scale',node.get('xScale')??1);
      if(name==='Rotation')parent.set('rotation',node.get('angle')??0);
    };
    for(const key of ['x','y','xScale','yScale','angle'])node.event(`${key}Changed`).connect(apply);
  });
  for(const name of ['SystemPalette','Palette'])invisible(name,node=>{
    const colors={window:'#0b0b0f',windowText:'#f3f3f6',base:'#15151c',text:'#f3f3f6',button:'#25252b',buttonText:'#f3f3f6',highlight:'#3a7bff',highlightedText:'#ffffff',mid:'#555555',dark:'#222222',light:'#999999',shadow:'#000000'};
    for(const [key,value]of Object.entries(colors))node.values.set(key,color(value));
  });
  for(const name of ['FileDialog','FolderDialog'])invisible(name,node=>{
    node.methods.open=()=>{
      const input=document.createElement('input');input.type='file';
      if(name==='FolderDialog')input.webkitdirectory=true;
      input.multiple=!!node.get('selectMultiple');
      input.addEventListener('change',()=>{
        const files=[...input.files];node.set('selectedFiles',files);node.set('files',files);
        node.set('selectedFile',files[0]??null);node.set('file',files[0]??null);node.event('accepted')();
      });input.addEventListener('cancel',()=>node.event('rejected')());input.click();
    };
  });
  invisible('PropertyAction',node=>{
    node.methods.start=()=>{const target=node.get('target');if(target)target[node.get('property')]=node.get('value');};
  });
  invisible('ItemSelectionModel',node=>{
    node.values.set('selectedIndexes',[]);
    node.values.set('currentIndex',-1);
    node.methods.select=(index,flags=3)=>{
      const old=node.get('selectedIndexes');
      const indexes=new Set(flags&1?[]:old);
      if(flags&4 || flags&8 && indexes.has(index))indexes.delete(index);
      else if(flags&10)indexes.add(index);
      const selected=[...indexes];
      if(old.length===selected.length&&selected.every((entry,i)=>entry===old[i]))return;
      node.set('selectedIndexes',selected);
      node.set('hasSelection',selected.length>0);
      node.event('selectionChanged')(selected.filter(i=>!old.includes(i)),old.filter(i=>!indexes.has(i)));
    };
    node.methods.setCurrentIndex=(index,flags=0)=>{
      node.set('currentIndex',index);
      if(flags)node.methods.select(index,flags);
    };
    node.methods.isSelected=index=>node.get('selectedIndexes').includes(index);
    node.methods.clearSelection=()=>node.methods.select(-1,1);
    node.methods.clear=()=>{node.methods.clearSelection();node.set('currentIndex',-1);};
  });
  runtime.registerNative('TreeView',node=>{
    const opened=new Set();
    let flattened=[],lastModel,revision;
    const refresh=()=>{
      node.treeRevision=(node.treeRevision??0)+1;
      runtime.invalidate();
    };
    node.treeRows=()=>{
      const model=node.get('model');
      const source=model?.$node;
      const version=source?.modelRevision;
      if(model===lastModel&&version===revision&&node.appliedRevision===node.treeRevision)return flattened;
      if(lastModel!==model)opened.clear();
      lastModel=model;
      revision=version;
      node.appliedRevision=node.treeRevision;
      flattened=[];
      const visit=(rows,depth)=>{
        for(const rowData of rows){
          const key=rowData.modelIndex??rowData;
          const hasChildren=!!rowData.hasChildren||!!rowData.children?.length;
          const expanded=hasChildren&&opened.has(key);
          flattened.push({...rowData,rowData,key,depth,hasChildren,expanded});
          if(expanded&&rowData.children)visit(rowData.children,depth+1);
        }
      };
      visit(Array.isArray(model)?model:source?.rows??[],0);
      node.set('rows',flattened.length,true);
      node.set('columns',1,true);
      return flattened;
    };
    node.methods.index=(row,column=0)=>column===0?node.treeRows()[row]?.key??-1:-1;
    node.methods.rowAtIndex=index=>node.treeRows().findIndex(row=>row.key===index);
    node.methods.isExpanded=row=>!!node.treeRows()[row]?.expanded;
    node.methods.expand=row=>{
      const entry=node.treeRows()[row];
      if(!entry?.hasChildren||entry.expanded)return;
      opened.add(entry.key);
      if(!entry.rowData.children){
        const source=node.get('model')?.$node;
        if(!source?.loadChildren)throw new Error('Tree model must supply children or loadChildren(index)');
        Promise.resolve(source.loadChildren(entry.key)).then(refresh,error=>{
          opened.delete(entry.key);
          refresh();
          runtime.report(error,'TreeView expansion');
        });
      }
      refresh();
      node.event('expanded')(row,1);
    };
    node.methods.collapse=row=>{
      const entry=node.treeRows()[row];
      if(!entry||!opened.delete(entry.key))return;
      refresh();
      node.event('collapsed')(row,false);
    };
    node.methods.toggleExpanded=row=>node.methods.isExpanded(row)?node.methods.collapse(row):node.methods.expand(row);
    node.methods.positionViewAtRow=(index,mode)=>{
      if(node.viewport){
        node.viewport.position(index,mode&128?1:mode&64?2:mode&32?0:4);
        return;
      }
      const item=node.delegateNodes?.[index];
      if(!item)return;
      const free=node.get('height')-item.get('height');
      const offset=mode&128?free/2:mode&64?free:0;
      node.set('contentY',Math.max(0,Math.min(node.get('contentHeight')-node.get('height'),item.get('y')-offset)));
    };
  });
  for(const name of ['RectangularShadow','ShaderEffectSource','ScrollIndicator','ScrollBar','ItemDelegate','TreeViewDelegate','DialogButtonBox','DropArea'])runtime.registerNative(name,node=>{
    if(name==='ScrollBar'){
      node.values.set('orientation',2);
      node.values.set('size',1);
      node.values.set('minimumSize',0);
      node.values.set('active',false);
      node.values.set('interactive',true);
      const view=node.parent;
      if(view?.flickContent){
        const horizontal=()=>view.get('ScrollBar.horizontal')===node.proxy;
        const attached=()=>horizontal()||view.get('ScrollBar.vertical')===node.proxy;
        const axis=(x,y)=>horizontal()?x:y;
        runtime.bind(node,'orientation',()=>horizontal()?1:2);
        runtime.bind(node,'size',()=>attached()?Math.min(1,
          view.get(axis('width','height'))/(view.get(axis('contentWidth','contentHeight'))||1)):1);
        runtime.bind(node,'position',()=>attached()?
          view.get(axis('contentX','contentY'))/(view.get(axis('contentWidth','contentHeight'))||1):0);
        node.scrollTo=ratio=>{
          if(!attached())return;
          const extent=view.get(axis('contentWidth','contentHeight'));
          view.set(axis('contentX','contentY'),Math.max(0,Math.min(1-node.get('size'),ratio))*extent);
        };
      }
      runtime.bind(node,'visualSize',()=>Math.min(1,Math.max(node.get('size'),node.get('minimumSize'))));
      runtime.bind(node,'visualPosition',()=>node.get('size')<1?
        node.get('position')*(1-node.get('visualSize'))/(1-node.get('size')):0);
    }
    if(name==='ItemDelegate'||name==='TreeViewDelegate')node.type='AbstractButton';
    if(name==='DropArea'){
      node.values.set('containsDrag',false);
      node.methods.acceptProposedAction=()=>node.set('accepted',true);
    }
    if(name==='RectangularShadow'){
      node.values.set('color',color('#40000000'));node.values.set('blur',10);
    }
  });
}
