// Browser implementation of Qt platform values used by the shared BenUI trees.
export class Color {
  constructor(r,g,b,a = 1) { Object.assign(this,{r,g,b,a}); }
  toString() { return `rgba(${Math.round(this.r*255)},${Math.round(this.g*255)},${Math.round(this.b*255)},${this.a})`; }
  get hslLightness(){return(Math.max(this.r,this.g,this.b)+Math.min(this.r,this.g,this.b))/2;}
}
export function color(value) {
  if (value instanceof Color) return value;
  if (typeof value === 'number') return new Color(((value>>16)&255)/255,((value>>8)&255)/255,(value&255)/255);
  if (typeof value !== 'string') return value;
  if (value === 'transparent') return new Color(0,0,0,0);
  const named = {white:'#ffffff',black:'#000000',red:'#ff0000',green:'#008000',blue:'#0000ff',gray:'#808080',grey:'#808080',yellow:'#ffff00',orange:'#ffa500'};
  let hex = named[value] ?? value;
  if (/^#[0-9a-f]{3}$/i.test(hex)) hex = '#'+[...hex.slice(1)].map(s=>s+s).join('');
  if (/^#[0-9a-f]{6}$/i.test(hex)) return new Color(parseInt(hex.slice(1,3),16)/255,parseInt(hex.slice(3,5),16)/255,parseInt(hex.slice(5,7),16)/255);
  if (/^#[0-9a-f]{8}$/i.test(hex)) return new Color(parseInt(hex.slice(3,5),16)/255,parseInt(hex.slice(5,7),16)/255,parseInt(hex.slice(7,9),16)/255,parseInt(hex.slice(1,3),16)/255);
  return value;
}

export function platform(runtime, options = {}) {
  const constants = {
    LeftButton:1,RightButton:2,MiddleButton:4,NoButton:0,
    NoFocus:0,TabFocus:1,ClickFocus:2,StrongFocus:3,
    Horizontal:1,Vertical:2,AlignLeft:1,AlignRight:2,AlignHCenter:4,AlignTop:32,AlignBottom:64,AlignVCenter:128,AlignCenter:132,
    Window:1,FramelessWindowHint:2048,Key_Escape:16777216,Key_Tab:16777217,Key_Backtab:16777218,
    Key_Backspace:16777219,Key_Return:16777220,Key_Enter:16777221,Key_Delete:16777223,
    Key_Left:16777234,Key_Up:16777235,Key_Right:16777236,Key_Down:16777237,Key_Space:32,
    ShiftModifier:33554432,ControlModifier:67108864,AltModifier:134217728,MetaModifier:268435456,
    ArrowCursor:0,PointingHandCursor:13,SizeHorCursor:6,SizeVerCursor:5,BlankCursor:10,
    ApplicationShortcut:2,WindowShortcut:1,PlainText:0,RichText:1,AutoText:2,MarkdownText:3,
    NoScrollPhase:0,ScrollBegin:1,ScrollUpdate:2,ScrollEnd:3,ScrollMomentum:4,
  };
  for (let code=65;code<=90;code++) constants[`Key_${String.fromCharCode(code)}`]=code;
  for (let code=48;code<=57;code++) constants[`Key_${String.fromCharCode(code)}`]=code;
  for (let i=1;i<=35;i++) constants[`Key_F${i}`]=16777263+i;
  const app = {arguments:[],name:options.name ?? 'BenUI',organization:options.organization ?? '',active:true};
  app.font={family:'Inter',pixelSize:14,...options.font};runtime.applicationFont=app.font;
  const styleHints=runtime.registerSingleton('__BrowserStyleHints',node=>{
    node.visual=false;
    const preference=globalThis.matchMedia?.('(prefers-color-scheme: dark)');
    const update=()=>node.set('colorScheme',preference?preference.matches?2:1:0,true);
    update();preference?.addEventListener('change',update);
    node.disposers.push(()=>preference?.removeEventListener('change',update));
  });
  app.screens=[{width:globalThis.screen?.width??globalThis.innerWidth??0,height:globalThis.screen?.height??globalThis.innerHeight??0,virtualX:globalThis.screen?.availLeft??0,virtualY:globalThis.screen?.availTop??0,availableWidth:globalThis.screen?.availWidth??globalThis.innerWidth??0,availableHeight:globalThis.screen?.availHeight??globalThis.innerHeight??0,devicePixelRatio:globalThis.devicePixelRatio??1}];
  const Qt = {...constants,
    application:app,platform:{os:'web',pluginName:'web'},styleHints:styleHints.proxy,
    rgba:(r,g,b,a) => new Color(r,g,b,a),
    alpha:(value,a)=>{const c=color(value);return new Color(c.r,c.g,c.b,a);},
    hsla:(h,s,l,a) => {
      const hue = n => { const k=(n+h*12)%12; return l-s*Math.min(l,1-l)*Math.max(-1,Math.min(k-3,9-k,1)); };
      return new Color(hue(0),hue(8),hue(4),a);
    },
    colorEqual:(a,b) => String(color(a)) === String(color(b)),
    lighter:(v,f=1.5) => { const c=color(v); return new Color(Math.min(1,c.r*f),Math.min(1,c.g*f),Math.min(1,c.b*f),c.a); },
    darker:(v,f=2) => { const c=color(v); return new Color(c.r/f,c.g/f,c.b/f,c.a); },
    tint:(background,foreground) => { const b=color(background),f=color(foreground); return new Color(b.r*(1-f.a)+f.r*f.a,b.g*(1-f.a)+f.g*f.a,b.b*(1-f.a)+f.b*f.a,b.a+f.a*(1-b.a)); },
    point:(x,y) => ({x,y}),size:(width,height) => ({width,height}),rect:(x,y,width,height) => ({x,y,width,height}),
    binding:fn => ({$binding:fn}),
    resolvedUrl:url => new URL(url,options.baseURL ?? globalThis.location?.href ?? 'http://localhost/').href,
    callLater:(fn,...args) => {
      if(typeof fn!=='function')throw new TypeError('Qt.callLater requires a function');
      queueMicrotask(() => {try{fn(...args);}catch(error){runtime.report(error,'Qt.callLater');}runtime.flush();});
    },
    openUrlExternally:url => globalThis.open?.(String(url),'_blank','noopener'),
    formatDate:(v,format) => formatDate(v,format),
    formatTime:(v,format) => formatDate(v,format),
    formatDateTime:(v,format) => formatDate(v,format),
    locale:() => ({name:globalThis.navigator?.language ?? 'en-US',firstDayOfWeek:1}),
    font:properties => properties,
    fontFamilies:() => {
      const candidates=['Inter','SF Pro','Noto Sans','DejaVu Sans','Liberation Sans','Arial','Helvetica','Noto Sans Mono','DejaVu Sans Mono','Liberation Mono','monospace','sans-serif'];
      return candidates.filter(fontAvailable);
    },
    quit:() => { runtime.dispose(); options.onQuit?.(); },
  };
  const type = {
    Text:{AlignLeft:1,AlignRight:2,AlignHCenter:4,AlignTop:32,AlignBottom:64,AlignVCenter:128,Wrap:1,WordWrap:1,WrapAnywhere:3,NoWrap:0,ElideNone:3,ElideLeft:0,ElideRight:1,ElideMiddle:2,PlainText:0,RichText:1,AutoText:2,NativeRendering:0,QtRendering:1},
    TextInput:{Normal:0,Password:2,PasswordEchoOnEdit:3,NoEcho:1},
    Image:{Stretch:0,PreserveAspectFit:1,PreserveAspectCrop:2,Tile:3,Ready:1,Loading:2,Error:3,Null:0},
    Window:{Windowed:2,Minimized:3,Maximized:4,FullScreen:5,AutomaticVisibility:1},
    Font:{Thin:100,ExtraLight:200,Light:300,Normal:400,Medium:500,DemiBold:600,Bold:700,ExtraBold:800,Black:900},
    ListView:{Beginning:0,Center:1,End:2,Visible:3,Contain:4,SnapToItem:1,Horizontal:1,Vertical:2},
    GridView:{Beginning:0,Center:1,End:2,Visible:3,Contain:4},
    Flickable:{StopAtBounds:0,DragOverBounds:1,HorizontalFlick:1,VerticalFlick:2,AutoFlickDirection:0},
    Easing:{Linear:0,InQuad:1,OutQuad:2,InOutQuad:3,OutCubic:6,InOutCubic:7,OutQuart:10,OutExpo:18},
    Popup:{NoAutoClose:0,CloseOnEscape:1,CloseOnPressOutside:2,CloseOnReleaseOutside:4},
    ScrollBar:{AsNeeded:0,AlwaysOff:1,AlwaysOn:2},
    Slider:{NoSnap:0,SnapAlways:1,SnapOnRelease:2},
    AbstractButton:{IconOnly:0,TextOnly:1,TextBesideIcon:2,TextUnderIcon:3},
    SystemPalette:{Active:0,Disabled:1,Inactive:2},
    Shape:{UnknownStatus:0,Ready:1,Loading:2},
    ShapePath:{WindingFill:0,OddEvenFill:1,RoundCap:32,FlatCap:0,SquareCap:16,RoundJoin:128,BevelJoin:64,MiterJoin:0,SolidLine:1,DashLine:2},
  };
  type.Label=type.Text; type.TextField=type.TextInput;
  const componentType=(name,enums={})=>Object.assign({[Symbol.hasInstance]:(value)=>{
    const node=value?.$node;if(!node)return false;
    if(name==='Item')return node.visual;
    if(name==='TextInput')return['TextInput','TextField'].includes(node.type);
    if(name==='TextEdit')return['TextEdit','TextArea'].includes(node.type);
    return node.type===name;
  }},enums);
  type.TextInput=componentType('TextInput',type.TextInput);type.TextEdit=componentType('TextEdit');type.TextField=type.TextInput;
  type.QtCore={StandardPaths:{HomeLocation:0,MusicLocation:4,DocumentsLocation:1}};
  type.QtCore.StandardPaths.AppConfigLocation=17;
  type.QtCore.StandardPaths.writableLocation=()=>`web-storage://${encodeURIComponent(options.name??'BenUI')}`;
  type.TableView={SelectCells:0,SelectRows:1,SelectColumns:2,SingleSelection:1,ContiguousSelection:2,ExtendedSelection:3,AlignTop:32,AlignBottom:64,AlignVCenter:128};
  type.TreeView=type.TableView;
  type.ItemSelectionModel={NoUpdate:0,Clear:1,Select:2,Deselect:4,Toggle:8,Current:16,Rows:32,Columns:64,ClearAndSelect:3};
  type.Dialog={NoButton:0,Ok:0x400,Save:0x800,Yes:0x4000,No:0x10000,Close:0x200000,Cancel:0x400000,Discard:0x800000,Apply:0x2000000,Reset:0x4000000};
  type.FileDialog={OpenFile:0,OpenFiles:1,SaveFile:2};
  type['Qt.labs.platform']={StandardPaths:type.QtCore.StandardPaths,FileDialog:type.FileDialog};
  type.Screen={width:globalThis.innerWidth??1280,height:globalThis.innerHeight??820,devicePixelRatio:globalThis.devicePixelRatio??1};
  type.GraphicsInfo={api:0,Software:0,Unknown:-1};
  type.PointerDevice={AllDevices:0x7fffffff,Mouse:1,TouchPad:2,TouchScreen:4};
  type.PointerHandler={CanTakeOverFromAnything:0x7fffffff,ApprovesTakeOverByAnything:0x7fffffff};
  type.Item=componentType('Item',{TopLeft:0,Top:1,TopRight:2,Left:3,Center:4,Right:5,BottomLeft:6,Bottom:7,BottomRight:8});
  type.Gradient={Vertical:2,Horizontal:1};
  type.ViewSection={FullString:0,FirstCharacter:1};
  type.Overlay={get overlay(){return runtime.window?.proxy??null;}};
  type.Animation={Infinite:-1};
  Qt.ColorScheme={Unknown:0,Light:1,Dark:2};
  type.StandardKey={Back:'Alt+Left',Forward:'Alt+Right',Copy:'Ctrl+C',Cut:'Ctrl+X',Paste:'Ctrl+V',SelectAll:'Ctrl+A',Undo:'Ctrl+Z',Redo:'Ctrl+Shift+Z',Find:'Ctrl+F',Open:'Ctrl+O',Save:'Ctrl+S',Close:'Ctrl+W',Quit:'Ctrl+Q'};
  runtime.palette=Object.fromEntries(Object.entries({window:'#0b0b0f',windowText:'#f3f3f6',base:'#15151c',text:'#f3f3f6',button:'#25252b',buttonText:'#f3f3f6',highlight:'#3a7bff',highlightedText:'#ffffff',mid:'#555555',dark:'#222222',light:'#999999',shadow:'#000000'}).map(([k,v])=>[k,color(v)]));
  Object.assign(runtime.globals.names,{Qt,...type,qsTr:s=>s,qsTranslate:(_,s)=>s});
  return Qt;
}

export function fontAvailable(family){
  if(['sans-serif','serif','monospace'].includes(family))return true;
  if(!globalThis.document)return false;
  if([...document.fonts].some(font=>font.family.replace(/["']/g,'')===family&&font.status==='loaded'))return true;
  const context=document.createElement('canvas').getContext('2d');
  const sample='mmmmmmmmmmlliWWWW0123456789';
  return ['monospace','serif','sans-serif'].some(fallback=>{
    context.font=`72px ${fallback}`;const baseline=context.measureText(sample).width;
    context.font=`72px "${family}",${fallback}`;return context.measureText(sample).width!==baseline;
  });
}

function formatDate(value,format = 'yyyy-MM-dd') {
  const d = value instanceof Date ? value : new Date(value);
  const pad = n => String(n).padStart(2,'0');
  if(!Number.isFinite(d.getTime()))return '';
  const tokens = {yyyy:String(d.getFullYear()),yy:pad(d.getFullYear()%100),MMMM:d.toLocaleString(undefined,{month:'long'}),MMM:d.toLocaleString(undefined,{month:'short'}),MM:pad(d.getMonth()+1),M:String(d.getMonth()+1),dd:pad(d.getDate()),d:String(d.getDate()),dddd:d.toLocaleString(undefined,{weekday:'long'}),ddd:d.toLocaleString(undefined,{weekday:'short'}),hh:pad(d.getHours()),h:String(d.getHours()),mm:pad(d.getMinutes()),m:String(d.getMinutes()),ss:pad(d.getSeconds()),s:String(d.getSeconds())};
  return String(format).replace(/'[^']*(?:''[^']*)*'|yyyy|yy|MMMM|MMM|MM|M|dddd|ddd|dd|d|hh|h|mm|m|ss|s/g,key=>key.startsWith("'")?key.slice(1,-1).replaceAll("''","'"):tokens[key]);
}
