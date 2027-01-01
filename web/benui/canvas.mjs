// QtQuick Canvas on the browser's real CanvasRenderingContext2D. App drawing
// handlers stay in QML; this adapter only supplies the platform drawing surface.
export function registerCanvas(runtime,renderer) {
  const ensure=node=>{
    if(node.canvasElement)return node.canvasElement;
    const element=document.createElement('canvas');node.canvasElement=element;
    node.canvasContexts=new Map();return element;
  };
  const resize=node=>{
    const element=ensure(node),ratio=globalThis.devicePixelRatio||1;
    const width=Math.max(0,Math.round((node.get('canvasSize.width')??node.get('width')??0)*ratio));
    const height=Math.max(0,Math.round((node.get('canvasSize.height')??node.get('height')??0)*ratio));
    if(element.width!==width||element.height!==height){element.width=width;element.height=height;node.canvasContexts.clear();}
    node.canvasRatio=ratio;
  };
  runtime.registerNative('Canvas',node=>{
    node.values.set('available',true);node.values.set('contextType','2d');
    node.values.set('renderTarget',0);node.values.set('renderStrategy',0);
    const context=kind=>{
      if(kind!=='2d')throw new Error(`BenUI Canvas context '${kind}' is unavailable.`);
      resize(node);
      if(!node.canvasContexts.has(kind)){
        const actual=ensure(node).getContext(kind);
        if(!actual)throw new Error('This browser could not create a 2D canvas context.');
        actual.setTransform(node.canvasRatio,0,0,node.canvasRatio,0,0);
        node.canvasContexts.set(kind,new Proxy(actual,{
          get:(target,key)=>{
            if(key==='reset')return()=>{target.reset();target.setTransform(node.canvasRatio,0,0,node.canvasRatio,0,0);};
            if(key==='drawImage'||key==='createPattern')return(image,...args)=>{
              const source=typeof image==='string'?node.canvasImages?.get(image):image?.$node?.canvasElement??image;
              if(!source)throw new Error(`Canvas image has not loaded: ${image}`);
              return target[key](source,...args);
            };
            const value=Reflect.get(target,key,target);
            return typeof value==='function'?value.bind(target):value;
          },
          set:(target,key,value)=>Reflect.set(target,key,value,target),
        }));
      }
      return node.canvasContexts.get(kind);
    };
    const paint=()=>{
      node.paintFrame=null;if(!node.alive||!node.get('visible')||!(node.get('width')>0)||!(node.get('height')>0))return;
      resize(node);node.event('paint')({x:0,y:0,width:node.get('width'),height:node.get('height')});node.event('painted')();
    };
    const requestPaint=()=>{
      if(node.paintFrame!==undefined&&node.paintFrame!==null)return;
      node.paintFrame=requestAnimationFrame(paint);
    };
    Object.assign(node.methods,{
      getContext:context,requestPaint,
      markDirty:requestPaint,
      toDataURL:(mime='image/png',quality)=>ensure(node).toDataURL(mime,quality),
      isImageLoaded:url=>{const image=node.canvasImages?.get(url);return image?.complete===true&&image.naturalWidth>0;},
      loadImage:url=>{
        node.canvasImages??=new Map();
        if(node.canvasImages.has(url))return;
        const image=new Image();node.canvasImages.set(url,image);
        image.addEventListener('load',()=>{if(node.canvasImages?.get(url)===image){node.event('imageLoaded')();requestPaint();}});
        image.addEventListener('error',()=>{if(node.canvasImages?.get(url)===image)runtime.report(new Error(`Canvas image could not load: ${url}`),'Canvas.loadImage');});
        image.src=renderer.imageURL(url);
      },
      unloadImage:url=>{const image=node.canvasImages?.get(url);node.canvasImages?.delete(url);if(image)image.src='';},
      requestAnimationFrame:callback=>requestAnimationFrame(time=>{if(node.alive)callback(time);}),
      cancelRequestAnimationFrame:handle=>cancelAnimationFrame(handle),
    });
    node.event('widthChanged').connect(requestPaint);node.event('heightChanged').connect(requestPaint);
    node.event('visibleChanged').connect(visible=>{if(visible)requestPaint();});
    node.disposers.push(()=>{if(node.paintFrame)cancelAnimationFrame(node.paintFrame);node.canvasImages?.clear();});
    queueMicrotask(requestPaint);
  });
  renderer.native.set('Canvas',ensure);
  runtime.globals.names.Canvas={Image:0,FramebufferObject:1,Immediate:0,Threaded:1,Cooperative:2};
  runtime.globals.names.Context2D={};
}

export const register=registerCanvas;
