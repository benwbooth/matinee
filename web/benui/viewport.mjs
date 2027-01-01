// Retained ListView geometry. Keep measured sizes across delegate eviction.
// The unmeasured region uses the average measured item extent, as ListView
// does. A sparse delta table avoids allocating one object per source row.
export class Viewport {
  constructor(view,count) {
    this.view=view;
    this.count=count;
    this.measured=new Map();
    this.estimate=0;
    this.anchor=0;
    this.gap=0;
    this.start=0;
    this.items=new Map();
  }
  measure(nodes) {
    let changed=false;
    for (const node of nodes) {
      const value=Number(node.get('height'));
      if (value>0 && Number.isFinite(value) && this.measured.get(node.sourceIndex)!==value) {
        this.measured.set(node.sourceIndex,value);
        changed=true;
      }
    }
    if (!changed) return;
    const samples=[...this.measured].sort((a,b)=>a[0]-b[0]);
    this.estimate=samples.reduce((sum,[index,height])=>sum+height,0)/samples.length;
    let adjustment=0;
    this.differences=[];
    for(const [index,height] of samples){
      if(height===this.estimate)continue;
      adjustment+=height-this.estimate;
      this.differences.push([index,adjustment]);
    }
  }
  offset(index) {
    let lo=0,hi=this.differences?.length??0;
    while(lo<hi){
      const middle=(lo+hi)>>>1;
      if(this.differences[middle][0]<index)lo=middle+1;
      else hi=middle;
    }
    return this.start+index*(this.estimate+this.gap)+(lo?this.differences[lo-1][1]:0);
  }
  rowAt(y) {
    if(!this.estimate||!this.count)return 0;
    let lo=0,hi=this.count;
    while(lo<hi){
      const middle=(lo+hi)>>>1;
      if(this.offset(middle+1)<=y)lo=middle+1;
      else hi=middle;
    }
    return Math.max(0,Math.min(this.count-1,lo));
  }
  window() {
    if(!this.estimate)return [0,Math.min(1,this.count)];
    const y=this.view.get('contentY'),height=this.view.get('height');
    const buffer=Math.max(this.estimate,this.view.get('cacheBuffer')||0);
    return [this.rowAt(y-buffer),Math.min(this.count,this.rowAt(y+height+buffer)+1)];
  }
  position(index,mode) {
    if(index<0||index>=this.count)return;
    const item=this.items.get(index);
    const start=this.offset(index),height=this.view.get('height');
    const extent=item?.get('height')??this.measured.get(index)??this.estimate;
    const old=this.view.get('contentY');
    let y=start;
    if(mode===1)y-=(height-extent)/2;
    else if(mode===2)y-=height-extent;
    else if(mode===3||mode===4||mode===undefined){
      if(start>=old&&start+extent<=old+height)return;
      if(start>old)y-=height-extent;
    }
    this.view.set('contentY',Math.max(0,Math.min(y,this.view.get('contentHeight')-height)));
  }
}

export function layoutViewport(view,set,size,gap) {
  const metrics=view.viewport;
  const head=view.get('headerItem')?.$node,foot=view.get('footerItem')?.$node;
  metrics.start=size(view,'topMargin')+(head?size(head,'height'):0);
  metrics.gap=gap;
  metrics.measure(view.delegateNodes);
  if(head)set(head,'y',size(view,'topMargin'));
  for(const item of view.delegateNodes)set(item,'y',metrics.offset(item.sourceIndex));
  const end=Math.max(0,metrics.offset(metrics.count)-(metrics.count?gap:0));
  if(foot)set(foot,'y',end);
  const extent=end+(foot?size(foot,'height'):0)+size(view,'bottomMargin');
  set(view,'contentHeight',extent);
  if(metrics.estimate){
    const limit=Math.max(0,extent-size(view,'height'));
    const current=size(view,'contentY');
    if(current>limit)set(view,'contentY',limit);
    const [start,stop]=metrics.window();
    if(metrics.first!==start||metrics.last!==stop)view.runtime.layoutChanged=true;
  }
}
