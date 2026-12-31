const $ = id => document.getElementById(id)
function el(tag,cls='',value=''){
  const n=document.createElement(tag)
  if(cls)n.className=cls
  n.textContent=value
  return n
}
const paths={
  video:'M3 6h12v12H3zM15 10l6-4v12l-6-4z',
  image:'M5 3h14q2 0 2 2v14q0 2-2 2H5q-2 0-2-2V5q0-2 2-2ZM3 17l5-5 4 4 4-6 5 6M10 8a1.5 1.5 0 1 1-3 0 1.5 1.5 0 1 1 3 0',
  browser:'M4 4h16q2 0 2 2v12q0 2-2 2H4q-2 0-2-2V6q0-2 2-2ZM2 9h20M5 6.5h.2m2.8 0h.2M12 12l6 2-2.5 1L14 18Z',
  download:'M12 3v12m-5-5 5 5 5-5M4 15v4a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-4',
  globe:'M21.5 12a9.5 9.5 0 1 1-19 0 9.5 9.5 0 1 1 19 0ZM2.5 12h19M12 2.5c-5 4.8-5 14.2 0 19 5-4.8 5-14.2 0-19Z',
  folderPlus:'M3 18V6a2 2 0 0 1 2-2h5l2.5 3H19q2 0 2 2v9q0 2-2 2H5q-2 0-2-2Z M9 14h6m-3-3v6',
  archive:'M3 4h18v4H3z M5 8v12h14V8 M10 12h4',
  wave:'M2 12h5L10 4l4 16 3-8h5',
  gauge:'M4 18a9.5 9.5 0 1 1 16 0H4ZM12 14l5-6M6 12h1m10 0h1M12 6v1',
  layers:'m12 3 10 5-10 5L2 8Z M2 12l10 5 10-5 M2 16l10 5 10-5',
  timeline:'M8 5h12M8 12h8M8 19h12M3 5h.2M3 12h.2M3 19h.2',
  compose:'M13 4H6a3 3 0 0 0-3 3v11a3 3 0 0 0 3 3h11a3 3 0 0 0 3-3v-7 M10 14l1-4L18.5 2.5a2.12 2.12 0 0 1 3 3L14 13Z',
  panel:'M5 4h14q2 0 2 2v12q0 2-2 2H5q-2 0-2-2V6q0-2 2-2 M9 4v16',
  folder:'M3 18V6a2 2 0 0 1 2-2h5l2.5 3H19q2 0 2 2v9q0 2-2 2H5q-2 0-2-2Z',
  files:'M9 3h6l5 5v9H8V4q0-1 1-1Z M15 3v6h5 M4 7v13q0 1 1 1h11',
  file:'M5 3h9l5 5v13H5Z M14 3v6h5',
  plus:'M5 12h14 M12 5v14',x:'M6 6l12 12M6 18 18 6',search:'M17.8 10.5a7.3 7.3 0 1 1-14.6 0 7.3 7.3 0 1 1 14.6 0ZM16 16l5 5',
  down:'M6 9l6 6 6-6',right:'M9 6l6 6-6 6',arrow:'M12 20V4m-7 7 7-7 7 7',downArrow:'M12 4v16m-7-7 7 7 7-7',
  terminal:'M4 6l6 6-6 6m9 0h7',more:'M5 12h.1M12 12h.1M19 12h.1',
  settings:'M5 8 5 5l3-1 2 1 2-2 3 .8 1 2 3 .4 1.5 3-1.5 2 .5 2 1 2-2 3-3 .2-1.5 2.5h-4l-1.5-2.5-3-.2-2-3 1-2 .5-2-1.5-2L5 8ZM15.5 12a3.5 3.5 0 1 1-7 0 3.5 3.5 0 1 1 7 0Z',
  diff:'M5 3H19q2 0 2 2v14q0 2-2 2H5q-2 0-2-2V5q0-2 2-2M8 9h8m-4-3v6m-4 4h8',
  shield:'M12 2 4 5v6c0 5 4 9 8 11 4-2 8-6 8-11V5l-8-3ZM8.8 11.7l2.3 2.3 4.6-5',
  box:'M12 2 3 7v10l9 5 9-5V7ZM3 7l9 5 9-5m-9 5v10M8 4.2l9 5',
  bug:'M8 8V6a4 4 0 0 1 8 0v2M6 10a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v5a6 6 0 0 1-12 0ZM6 10 3 7m15 3 3-3M6 13H2m16 0h4M6 17l-3 3m15-3 3 3M12 12v8',
  tests:'M8 3h8m-6 0v7L4 20q0 1 2 1h12q2 0 2-1l-6-10V3M8 14h8',
  copy:'M9 8h10q2 0 2 2v9q0 2-2 2H9q-2 0-2-2v-9q0-2 2-2ZM15 5V4q0-1-1-1H5Q3 3 3 5v9q0 1 1 1',
  stop:'M7 6h10q1 0 1 1v10q0 1-1 1H7q-1 0-1-1V7q0-1 1-1Z',
  check:'M4 12l5 5L20 6',queue:'M4 5h15M4 11h10M4 17h5m5 0h7m-3-3 3 3-3 3',
  undo:'M3 10h11a6 6 0 0 1 6 6v3M3 10l6-6M3 10l6 6',chat:'M3.5 5a2 2 0 0 1 2-2h13a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H9l-5.5 3Z',
  info:'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0ZM12 11v5m0-9v.4',
  key:'M4 5h16q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V7q0-2 2-2M6 9h.2M10 9h.2M14 9h.2M18 9h.2M6 12h.2M10 12h.2M14 12h.2M18 12h.2M8 15h8'
}
function icon(key,cls=''){
  const svg=document.createElementNS('http://www.w3.org/2000/svg','svg')
  const path=document.createElementNS(svg.namespaceURI,'path')
  for(const [k,v] of Object.entries({viewBox:'0 0 24 24',class:'ico '+cls,fill:key==='stop'?'currentColor':'none',stroke:'currentColor','stroke-linecap':'round','stroke-linejoin':'round','stroke-width':key==='more'?3.8:1.75,'aria-hidden':'true'}))svg.setAttribute(k,v)
  path.setAttribute('d',paths[key]||paths.file);svg.append(path);return svg
}
for(const n of document.querySelectorAll('[data-i]')){
  n.prepend(icon(n.dataset.i))
  if(n.title)n.setAttribute('aria-label',n.title)
}
function button(name,label,fn,cls=''){
  const b=el('button',cls)
  if(name)b.append(icon(name))
  if(label)b.append(el('span','',label))
  b.onclick=()=>guard(fn)
  return b
}
let toastTimer
function toast(text){
  clearTimeout(toastTimer)
  $('toast').textContent=text;$('toast').hidden=false
  toastTimer=setTimeout(()=>$('toast').hidden=true,3200)
}
async function guard(fn){
  try{return await fn()}catch(e){if($('dialog').open)$('dialog').close();toast(e.message||String(e))}
}
async function copy(text){await navigator.clipboard.writeText(text);toast('已复制')}
const efforts={low:'快速',adaptive:'自动',high:'深入',max:'最高',off:'关闭思考'}
const modes={
  read:['只读','仅查看和搜索文件，不能运行命令、应用或撤销改动。','search'],
  review:['审阅后写入','在副本中编辑和测试。你审阅确认后，改动才会写入工作区。','shield'],
  auto:['自动写入','任务正常完成后自动应用改动，包括删除文件。可撤销最近一次写入。','terminal']
}
let draftMode='review'
const permission=()=>home?draftMode:tr()?.permission||'review'
const prompts=[
  '请浏览这个项目，概括它的用途、主要目录和运行方式，标出最值得先读的文件。',
  '请检查当前项目中最可能导致运行失败的地方，先复现，再给出最小修复并验证。',
  '请为项目的核心功能补充单元测试，覆盖正常路径和边界条件，并运行测试。'
]
const input=$('input'),sc=$('scroll')
let s,threads=[],archived=[],lastSeq=-1,liveBytes=0,connected=false,working=false
let home=sessionStorage.view!=='thread',effort=localStorage.effort||'low'
let drawer='',revision='',follow=true,clock=Date.now(),files=null
let pendingSync=false,needList=false,syncing,watchTimer
const encoder=new TextEncoder()
const fmt=n=>n>=1000?(n/1000).toFixed(1)+'k':String(n)
const age=ms=>{const t=Math.max(0,(Date.now()-ms)/1000);return t<60?'刚刚':t<3600?Math.floor(t/60)+' 分钟':t<86400?Math.floor(t/3600)+' 小时':Math.floor(t/86400)+' 天'}
const tr=()=>s?.thread
const busy=()=>!!s?.busy
const activeProject=()=>s?.project?.id||'work'
const projectName=id=>s?.projects?.find(p=>p.id===id)?.name||'work'
const draftId=()=>home?'new:'+activeProject():tr()?.id
const foldedProjects=new Set()
const drafts=new Map()
const webModes={
  off:['不联网','普通消息只使用本地工具，禁用自动搜索和浏览器。','shield'],
  auto:['自动联网','需要公开资料时先搜索，查看指定网页或操作页面时再打开浏览器。','globe'],
  force:['每轮搜索','每轮先搜索，再按需使用浏览器。网络不可用时继续离线处理。','search']
}
let draftWeb='auto',webRetryAt=0
const webMode=()=>home?draftWeb:tr()?.web_mode||'auto'
const webWait=()=>Math.max(0,Math.ceil((webRetryAt-Date.now())/1000))
async function chooseWeb(mode){
  if(!Object.hasOwn(webModes,mode))throw new Error('无法识别联网模式')
  if(busy()||working||!connected)return toast('请等待当前任务结束后再切换联网模式')
  if(home){draftWeb=mode;controls()}
  else await action('web_mode',{text:mode,web_mode:webMode()})
  input.focus()
  toast('已切换为「'+webModes[mode][0]+'」')
}
function webSettings(){
  if(busy())return toast('请等待当前任务结束后再切换联网模式')
  const b=modal('联网搜索与浏览器'),list=el('div','mode-list')
  const current=webMode(),key=draftId()
  for(const [mode,[label,desc,image]] of Object.entries(webModes)){
    const selected=current===mode
    const item=button(image,'',async()=>{
      if(key!==draftId()||current!==webMode())throw new Error('会话状态已变化，请重新选择')
      if(!selected)await chooseWeb(mode)
      dismiss();input.focus()
    })
    const copy=el('span')
    copy.append(el('b','',label+(mode==='auto'?' · 默认':'')),el('small','',desc))
    item.append(copy);item.setAttribute('aria-pressed',String(selected))
    if(selected)item.append(icon('check'))
    list.append(item)
  }
  b.append(list,el('p','','模式按会话保存。浏览器不可用时自动回退搜索。/web 和 /browser 可单独开启本轮工具。公开关键词会发送至 Yahoo! JAPAN 或 Bing，处理敏感内容时请关闭联网。'))
  if(webWait())b.append(el('p','','搜索源暂时不可用，约 '+webWait()+' 秒后可重试。'))
}
function webLabel(){
  const mode=webMode(),btn=$('webSearch'),wait=mode!=='off'&&webWait()
  const [label,description]=webModes[mode]
  btn.dataset.mode=wait?'paused':mode
  $('webLabel').textContent=wait?'搜索暂停':label
  btn.title=wait?label+' · 搜索暂停，'+wait+' 秒后可重试':label+' · '+description
  btn.setAttribute('aria-label','联网模式 · '+label+(wait?' · 搜索暂停':''))
}
function stash(){if(draftId())drafts.set(draftId(),input.value)}
function changeView(fresh){
  draftWeb='auto'
  stash()
  draftMode='review'
  home=fresh;sessionStorage.view=fresh?'new':'thread'
  input.value=drafts.get(draftId())||''
  revision='';follow=true;dismiss();closeDrawer();closeSide();hideChoices()
}
async function post(path,obj){
  const r=await fetch('./api/'+path,{method:'POST',headers:{'X-Fast-Agent-UI':'1','Content-Type':'application/json'},body:JSON.stringify(obj)})
  if(!r.ok){
    await r.body?.cancel().catch(()=>{})
    throw new Error('无法访问 FastAgent 服务，请检查连接 ('+r.status+')')
  }
  return r
}
async function call(method,params={},extra={}){
  const res=await (await post('call',{method,params:{permission:permission(),model_revision:s?.connection?.revision,...params},project:activeProject(),thread:tr()?.id,run:s?.run,...extra})).json()
  if(res.error)throw new Error(res.error)
  return res.result
}
function link(ok,message){
  connected=ok
  document.body.classList.toggle('online',ok)
  $('link').textContent=ok?'已连接':message||'重新连接中'
  $('notice').hidden=ok
  if(!ok)$('notice').textContent=message||'连接中断，正在重新连接…'
  controls()
}
function sync(list=false){
  pendingSync=true;needList||=list
  if(syncing)return syncing
  syncing=(async()=>{
    while(pendingSync){
      pendingSync=false
      const wantList=needList;needList=false
      const next=await call('snapshot',{}, {list:wantList})
      if(next.seq<lastSeq){pendingSync=true;needList||=wantList;continue}
      const changed=tr()?.id!==next.thread.id
      const switched=!!s&&activeProject()!==next.project.id
      const entering=next.busy&&home
      const previous=s?.run
      if((changed&&!home)||switched){stash();closeDrawer();hideChoices();revision=''}
      s=next;lastSeq=next.seq
      webRetryAt=Date.now()+(next.web_delay||0)*1000
      if(switched){
        draftWeb='auto'
        draftMode='review'
        foldedProjects.delete(activeProject())
        input.value=drafts.get(draftId())||''
      }
      if(next.threads)threads=next.threads
      if(next.archived)archived=next.archived
      if(entering)changeView(false)
      if(changed&&!home){
        input.value=drafts.get(draftId())||'';follow=true
        if(!tr().title&&!tr().items.length&&!s.busy)changeView(true)
      }
      if(previous!==s.run||changed){clock=Date.now()-s.elapsed*1000;files=null}
      liveBytes=encoder.encode(s.text).length
      link(true);render()
      if(home&&files===null)getFiles().then(starters).catch(()=>{})
    }
  })().finally(()=>syncing=null)
  return syncing
}
async function watch(){
  let reader
  try{
    const r=await post('watch',{})
    reader=r.body.pipeThrough(new TextDecoderStream()).getReader()
    let buffer=''
    for(;;){
      const {value,done}=await reader.read()
      if(done)break
      buffer+=value
      const lines=buffer.split('\n')
      buffer=lines.pop()
      for(const l of lines){
        if(!l)continue
        const e=JSON.parse(l)
        if(e.event==='ready'){lastSeq=-1;await sync(true)}
        else if(e.event==='fault'){toast(e.message);await sync(true)}
        else if(e.event==='refresh'){if(e.seq==null||e.seq>lastSeq)await sync(e.list!==false)}
        else if((e.event==='delta'||e.event==='progress')&&e.seq>lastSeq){
          if(e.run!==s?.run||e.thread!==tr()?.id||e.offset!==liveBytes){await sync();continue}
          lastSeq=e.seq;s.text+=e.text;liveBytes+=encoder.encode(e.text).length
          s.activity=e.activity||'正在回答';s.draft=e.draft;s.speed=e.speed;queueLive()
        }
      }
    }
  }catch(err){
    link(false,err.message.includes('终端')?err.message:null)
  }finally{
    if(reader)reader.cancel().catch(()=>{})
    if(connected)link(false)
    clearTimeout(watchTimer);watchTimer=setTimeout(watch,1800)
  }
}
async function action(name,params={}){
  if(working)throw new Error('正在处理上一个操作')
  working=true;controls()
  try{
    const value=await call(name,params)
    await sync(true)
    return value
  }catch(err){sync(true).catch(()=>{});throw err}
  finally{working=false;controls()}
}


// Render model text as text nodes. No HTML or remote images are interpreted.
function inline(parent,text){
  const parts=text.split(/(`[^`\n]+`|\*\*[^*\n]+\*\*|\[[^\]\n]+\]\(https?:\/\/[^)\s]+\))/g)
  for(const token of parts){
    if(token.length>1&&token.startsWith('`')&&token.endsWith('`'))parent.append(el('code','',token.slice(1,-1)))
    else if(token.length>4&&token.startsWith('**')&&token.endsWith('**'))parent.append(el('strong','',token.slice(2,-2)))
    else if(/^\[[^\]]+\]\(https?:\/\//.test(token)){
      const i=token.indexOf('](')
      const a=el('a','',token.slice(1,i));a.href=token.slice(i+2,-1);a.target='_blank';a.rel='noreferrer noopener';parent.append(a)
    }else parent.append(token)
  }
  return parent
}
function markdown(text){
  const root=el('div','md')
  const lines=text.trim().split('\n')
  for(let i=0;i<lines.length;){
    const line=lines[i++]
    if(!line.trim())continue
    if(line.trimStart().startsWith('```')){
      const code=[]
      while(i<lines.length&&!lines[i].trimStart().startsWith('```'))code.push(lines[i++])
      i++
      const wrap=el('div','code'),head=el('div','code-head'),source=code.join('\n')
      head.append(line.trim().slice(3)||'代码',button('copy','复制',()=>copy(source)))
      wrap.append(head,el('pre','',source));root.append(wrap)
    }else if(/^#{1,6} /.test(line)){
      root.append(inline(el(line.startsWith('###')?'h3':'h2'),line.replace(/^#+ /,'')))
    }else if(line.includes('|')&&/^\s*\|?\s*:?-{2,}.*\|/.test(lines[i]||'')){
      const box=el('div','table'),table=el('table')
      const add=(line,tag)=>{
        const rr=el('tr')
        for(const part of line.trim().replace(/^\||\|$/g,'').split('|'))rr.append(inline(el(tag),part.trim()))
        table.append(rr)
      }
      i++;add(line,'th')
      while(i<lines.length&&lines[i].includes('|'))add(lines[i++],'td')
      box.append(table);root.append(box)
    }else if(/^\s*(?:[*+-]|\d+\.) /.test(line)){
      const list=el(/^\s*\d/.test(line)?'ol':'ul')
      for(i--;i<lines.length&&/^\s*(?:[*+-]|\d+\.) /.test(lines[i]);i++)list.append(inline(el('li'),lines[i].replace(/^\s*(?:[*+-]|\d+\.) /,'')))
      root.append(list)
    }else if(line.startsWith('> '))root.append(inline(el('blockquote'),line.slice(2)))
    else{
      let para=line
      while(i<lines.length&&lines[i].trim()&&!/^\s*(?:#{1,6} |```|> |[*+-] |\d+\. |\|)/.test(lines[i]))para+='\n'+lines[i++]
      root.append(inline(el('p'),para))
    }
  }
  return root
}
const browserActions={open:'打开页面',snapshot:'读取页面',click:'点击元素',type:'填入文本',press:'按键',scroll:'滚动页面',back:'返回上一页',wait:'等待页面',download:'下载文件'}
function browserDialog(){
  if(busy()||working||!connected)return toast('请等待当前任务结束后再打开浏览器')
  const id=draftId(),b=modal('操作网页'),form=el('div','model-form browser-form')
  const address=el('input'),task=el('textarea'),note=el('small')
  address.placeholder='https://example.com/'
  address.setAttribute('aria-label','起始网址')
  address.autocomplete='off';address.spellcheck=false
  task.placeholder='描述要在网页上完成的任务…'
  task.setAttribute('aria-label','网页操作要求');task.rows=3
  const current=input.value.trim()
  task.value=current.startsWith('/browser')?'':current
  const demo=button('browser','试用练习页',()=>{
    address.value='demo'
    task.value='输入 Rust 并点击查询，告诉我匹配码。向下滚动，读取页尾标记。'+(permission()==='read'?'':'下载示例 CSV。')
    task.focus()
  })
  const go=button('arrow','填入任务',()=>{
    const link=address.value.trim()
    if(link!=='demo'){
      let u
      try{u=new URL(link)}catch{}
      if(!u||u.protocol!=='https:'||u.password||u.username||u.port||/\s/.test(link)){
        note.textContent='请填写不含登录凭据的公开 HTTPS 地址。';address.focus();return
      }
    }
    if(id!==draftId()||busy())throw new Error('请在当前会话重新打开')
    dismiss();input.value='/browser '+link+' '+(task.value.trim()||'读取页面并总结主要内容。')
    hideChoices();controls();stash();input.focus()
  },'primary')
  const row=el('div','mode-actions')
  row.append(demo,el('span','spacer'),go)
  note.textContent='独立临时浏览器，仅访问同一网站的公开 HTTPS 页面。不会带入登录信息、历史对话或项目文件。请勿输入密码或隐私数据。'
  form.append(el('b','','起始网址'),address,el('b','','操作要求'),task,note,row)
  b.append(form);address.focus()
}
async function attachment(meta){
  const thread=tr()?.id
  const result=await call('download',{source:meta.run,leaf:meta.leaf})
  if(thread!==tr()?.id)throw new Error('当前会话已变化')
  const bytes=Uint8Array.from(atob(result.data),c=>c.charCodeAt(0))
  if(bytes.length!==meta.size)throw new Error('附件不完整，请重试')
  return {bytes,name:result.name}
}
async function saveBrowserFile(meta){
  const {bytes,name}=await attachment(meta)
  const url=URL.createObjectURL(new Blob([bytes],{type:'application/octet-stream'}))
  const link=el('a');link.href=url;link.download=name
  link.click();setTimeout(()=>URL.revokeObjectURL(url),30000)
}
function browserFile(meta){
  if(meta.mime==='video/mp4'&&meta.video_id){
    const card=el('div','image-result')
    const preview=button('video',`播放视频 · ${meta.width} × ${meta.height} · ${(meta.frames/meta.fps).toFixed(1)} s`,async()=>{
      const {bytes}=await attachment(meta)
      const dialog=el('dialog','image-dialog'),video=el('video')
      const url=URL.createObjectURL(new Blob([bytes],{type:'video/mp4'}))
      video.controls=true;video.playsInline=true;video.src=url
      const bar=el('div','image-result')
      bar.append(el('small','',`MP4 · ${meta.fps} fps · Seed ${meta.seed}`),
        button('download','保存',()=>saveBrowserFile(meta)),button(null,'关闭',()=>dialog.close()))
      dialog.append(video,bar)
      dialog.onclose=()=>{video.pause();URL.revokeObjectURL(url);dialog.remove()}
      dialog.onclick=e=>{if(e.target===dialog)dialog.close()}
      document.body.append(dialog);dialog.showModal()
    })
    card.append(preview,button('download','保存 MP4',()=>saveBrowserFile(meta)),button('copy','复制 ID',()=>copy(meta.video_id)))
    return card
  }
  if(meta.mime==='image/png'&&meta.image_id){
    const card=el('div','image-result')
    const preview=button('image',`预览图片 · ${meta.width} × ${meta.height}`,async()=>{
      const thread=tr()?.id
      const result=await call('download',{source:meta.run,leaf:meta.leaf})
      if(thread!==tr()?.id)return
      const dialog=el('dialog','image-dialog'),img=el('img')
      img.alt=meta.name;img.src='data:image/png;base64,'+result.data
      const close=button(null,'关闭',()=>dialog.close())
      const bar=el('div','image-result')
      bar.append(el('small','',`PNG · Seed ${meta.seed}`),button('download','保存',()=>saveBrowserFile(meta)),close)
      dialog.append(img,bar);dialog.onclose=()=>dialog.remove()
      dialog.onclick=e=>{if(e.target===dialog)dialog.close()}
      document.body.append(dialog);dialog.showModal()
    })
    card.append(preview,button('download','保存 PNG',()=>saveBrowserFile(meta)),button('copy','复制 ID',()=>copy(meta.image_id)))
    return card
  }
  const size=meta.size<1024?meta.size+' B':(meta.size/1024).toFixed(1)+' KB'
  const a=button('download',meta.name,()=>saveBrowserFile(meta),'browser-file')
  a.append(el('small','',size));a.title='保存到本机 · '+meta.name
  return a
}
const toolNames={world_create:'创建世界',world_move:'移动视角',video_generate:'生成视频',video_animate:'图生视频',image_generate:'生成图片',image_edit:'编辑图片',Browser:'浏览器',Bash:'命令',Search:'搜索',WebSearch:'联网搜索',Read:'读取',Write:'新建',Edit:'编辑',UpdatePlan:'更新计划',Recall:'查看记录'}
const toolIcons={world_create:'globe',world_move:'video',video_generate:'video',video_animate:'video',image_generate:'image',image_edit:'image',Browser:'browser',Bash:'terminal',Search:'search',WebSearch:'globe',Read:'file',Write:'file',Edit:'compose',UpdatePlan:'queue',Recall:'undo'}
const shortPath=s=>(s||'').replace(/^\/workspace\//,'')
const traceWarning=v=>v.name==='Bash'&&v.exit===0&&/Traceback \(most recent call last\):|^Warning: (?:Python traceback|possible masked failure)/.test(v.preview||'')
const took=ms=>ms<1000?ms+' ms':(ms/1000).toFixed(1)+' 秒'
function commandTitle(label){
  const first=label.trim().replace(/^(?:(?:cd\s+(?:\/workspace\/?|\.|['"]\/workspace['"])|set -[a-z]+|\w+=\S+)\s*(?:&&|;|\n)\s*)+/,'').split('\n',1)[0]
  if(/^python3? -m unittest\b/.test(first))return '运行单元测试'
  if(/^python3? -m py_compile\b/.test(first))return '检查 Python 语法'
  if(/^git (?:log|show)\b/.test(first))return '查看提交记录'
  const script=first.match(/\bpython3?\s+([^\s]+\.py)\b/)
  if(script)return '运行 '+shortPath(script[1])
  if(/^(?:pwd|ls|find|tree)\b/.test(first))return '查看项目结构'
  if(/^git (status|diff|ls-files)\b/.test(first))return '检查工作区改动'
  if(/^(?:make (?:check|test)|(?:python3? -m )?pytest|cargo test|npm (?:run )?test)\b/.test(first))return '运行测试'
  if(/^python3? -m http\.server\b/.test(first))return '验证本地服务'
  if(/^(?:command -v|which |for \w+ in )/.test(first))return '检查可用工具'
  if(/^python3? (?:-|<<)/.test(first))return '运行 Python 脚本'
  return first.split(/\s*(?:&&|\|\||;)\s*/,1)[0]||'运行命令'
}
function sourceLinks(text){
  const box=el('div','search-results')
  const [provider,...hits]=text.trim().split(/\n\n+/)
  box.append(el('p','',provider))
  for(const hit of hits){
    const [title,url,summary]=hit.split('\n')
    let u
    try{u=new URL(url)}catch{continue}
    if(!['http:','https:'].includes(u.protocol)||u.username||u.password)continue
    const a=el('a','',title)
    a.href=u.href;a.title=u.href;a.target='_blank';a.rel='noreferrer noopener'
    box.append(a,el('small','',u.hostname),el('p','',summary||''))
  }
  return box
}
function tool(v,index,opened){
  const d=el('details','tool'),head=el('summary')
  const caution=traceWarning(v),bad=v.ok===false,code=v.name==='Bash'
  const label=v.name==='Browser'?(browserActions[v.label]||v.label):code?commandTitle(v.label||''):v.name==='WebSearch'?v.label:shortPath(v.label)
  d.dataset.index='t'+index;d.open=opened.has(d.dataset.index)
  head.append(v.ok==null?el('span','spinner'):icon(toolIcons[v.name]||'box'),
    el('span','verb',toolNames[v.name]||v.name),el('span','tool-name',label))
  head.title=label
  if(bad||caution)head.append(el('small','issue',bad?'出错':'输出含异常'))
  else if(v.lines)head.append(el('small','',v.lines+' 行'))
  if(v.ms!=null)head.append(el('small','duration',took(v.ms)))
  head.append(icon('right','chev'))
  d.append(head)
  if(v.plan?.length){
    const plan=el('div','plan')
    for(const item of v.plan){
      const n=el('div')
      n.append(item.status==='in_progress'?el('span','spinner'):item.status==='completed'?icon('check','plus'):el('span','','○'),item.step)
      plan.append(n)
    }
    d.append(plan)
  }else{
    const box=el('div','tool-body')
    if(v.label&&v.name!=='Browser'){
      const body=el('div','tool-source')
      body.append(el('pre','',v.label))
      const cp=button('copy','',()=>copy(v.label),'icon')
      cp.title=code?'复制命令':'复制内容'
      cp.setAttribute('aria-label',cp.title)
      body.append(cp);box.append(body)
    }
    if(v.preview)box.append(v.name==='WebSearch'&&!bad?sourceLinks(v.preview):el('pre','tool-output',v.preview))
    if(v.exit!=null)box.append(el('div','exit', '退出码 '+v.exit+(caution?' · 输出中含异常或编译错误，请核对实际结果':'')))
    d.append(box)
  }
  return d
}
function groupTitle(rows){
  const files=new Set(),counts={Bash:0,Read:0,Search:0,WebSearch:0,Browser:0},parts=[]
  for(const v of rows){
    if(['Edit','Write'].includes(v.name)&&v.ok===true&&v.label)files.add(shortPath(v.label))
    if(Object.hasOwn(counts,v.name))counts[v.name]++
  }
  if(files.size)parts.push('修改 '+files.size+' 个文件')
  if(counts.Read)parts.push('读取 '+counts.Read+' 次')
  if(counts.Search)parts.push('搜索 '+counts.Search+' 次')
  if(counts.Browser)parts.push('操作网页 '+counts.Browser+' 次')
  if(counts.WebSearch)parts.push('联网搜索 '+counts.WebSearch+' 次')
  if(counts.Bash)parts.push('运行 '+counts.Bash+' 条命令')
  return parts.join(' · ')||'工具调用 '+rows.length+' 次'
}
function toolsGroup(rows,start,opened){
  if(rows.length===1)return tool(rows[0],start,opened)
  const d=el('details','tool-group'),head=el('summary'),body=el('div','steps')
  const bad=rows.filter(v=>v.ok===false).length,warn=rows.filter(traceWarning).length
  d.dataset.index='g'+start;d.open=opened.has(d.dataset.index)
  const active=rows.at(-1).ok==null
  head.append(active?el('span','spinner'):icon('timeline'),el('span','tool-total',groupTitle(rows)))
  if(bad)head.append(el('span','issue',bad+' 次出错'))
  if(warn)head.append(el('span','issue',warn+' 条提醒'))
  head.append(icon('right','chev'))
  const fill=()=>{
    if(body.childElementCount)return
    rows.forEach((v,i)=>body.append(tool(v,start+i,opened)))
  }
  if(d.open)fill()
  d.ontoggle=()=>{if(d.open)fill()}
  d.append(head,body)
  return d
}
function transcript(){
  const t=tr()
  const key=[t.id,t.items.length,t.items.at(-1)?.ok,t.updated].join('_')
  if(key===revision)return
  revision=key
  const opened=new Set(Array.from($('log').querySelectorAll('details[open]'),d=>d.dataset.index))
  for(const d of $('log').querySelectorAll(':scope > .tool[open]'))opened.add('g'+d.dataset.index.slice(1))
  if($('log').dataset.thread!==t.id)opened.clear()
  $('log').dataset.thread=t.id
  const log=document.createDocumentFragment()
  let last=''
  for(let i=0;i<t.items.length;i++){
    const v=t.items[i]
    if(['user','steer'].includes(v.kind)){
      const row=el('div','user '+v.kind);row.append(el('div','',v.text));log.append(row)
    }else if(v.kind==='tool'){
      const start=i
      if(!v.plan)while(t.items[i+1]?.kind==='tool'&&!t.items[i+1].plan)i++
      const rows=t.items.slice(start,i+1)
      log.append(toolsGroup(rows,start,opened))
      for(const item of rows)if(item.download)log.append(browserFile(item.download))
    }else if(v.kind==='assistant'||v.kind==='note'){
      log.append(markdown(v.text));if(v.kind==='assistant')last=v.text
    }else if(v.kind==='result'){
      const a=el('div','actions'),content=last
      if(content){
        const cp=button('copy','',()=>copy(content),'icon');cp.title='复制回答';a.append(cp)
      }
      const summary=el('span','',(v.ms/1000).toFixed(1)+' 秒 · '+fmt(v.used?.output||0)+' 输出 tokens')
      if(v.speed)summary.title='单流均速 '+rateText(v.speed.decode)+' tok/s · Prefill '+prefillText(v.speed)+' tok/s'
      a.append(summary)
      if(v.stop!=='done')a.append(el('span','error','停止 · '+v.stop))
      if(v.verification==='targeted_checks_passed')a.append(el('span','plus','检查通过'))
      if(v.verification==='failing')a.append(el('span','minus','检查未通过'))
      log.append(a);last=''
    }else log.append(el('div','status '+v.kind,v.text||''))
  }
  $('log').replaceChildren(log)
}
function down(force=false){
  if(follow||force)requestAnimationFrame(()=>{sc.scrollTop=sc.scrollHeight;follow=true;$('latest').hidden=true})
}
sc.onscroll=()=>{
  follow=sc.scrollHeight-sc.clientHeight-sc.scrollTop<68
  $('latest').hidden=follow||home
}
$('latest').onclick=()=>down(true)
let frame=0,shownText=''
const rateText=n=>n==null?'—':n.toLocaleString('en-US')
const prefillText=m=>(m?.prefill_estimated&&m.prefill!=null?'≈':'')+rateText(m?.prefill)
function drawSpeed(m){
  const box=$('speed'),live=busy()&&!!m?.streaming
  const value=live?m.live:null
  const signature=[live,value,m?.decode,m?.prefill,m?.prefill_estimated,m?.calls,m?.matched].join('/')
  if(box.dataset.version===signature)return
  box.dataset.version=signature
  box.classList.toggle('live',live)
  $('liveValue').textContent=rateText(value)
  $('decodeValue').textContent=rateText(m?.decode)
  $('prefillValue').textContent=prefillText(m)
  $('liveRate').title='当前请求最近约 0.56 秒的生成速度，由本地分词器估算。'
  $('decodeRate').title='本轮单流平均生成速度，按解码时间加权，不含 Prefill、排队和工具耗时。'+(live?'当前请求先估算，结束后用接口用量校准。':'')
  const source=live?'当前请求':m?.calls?'本轮匹配 '+m.matched+'/'+m.calls+' 次请求':'本轮暂无匹配样本'
  $('prefillRate').title=source+(m?.prefill_estimated?'。估算值为未缓存输入量除以首个内容块到达前的时间，包含排队和传输。':'。仅计算未命中缓存的输入 token，除以 P 端前向耗时。')
}
function drawUsage(tokens){
  const usage=$('footUsage')
  usage.hidden=!tokens
  if(!tokens)return
  const pct=Math.min(100,Math.round(tokens/180000*100))
  $('usageArc').setAttribute('stroke-dasharray',pct+' 100')
  $('contextSize').textContent=fmt(tokens)+' / 180k'
  $('contextPct').textContent=pct+'%'
  usage.title='上下文已使用约 '+tokens.toLocaleString('en-US')+' / 180,000 tokens（'+pct+'%）'
}
function queueLive(){
  if(!frame)frame=requestAnimationFrame(()=>{frame=0;if(!home&&s)drawLive()})
}
function drawLive(){
  const live=$('live'),v=s.draft
  if(shownText!==s.text||(!live.firstChild&&s.text.trim())){
    shownText=s.text
    live.replaceChildren(...(s.text.trim()?[markdown(s.text)]:[]))
  }
  live.classList.toggle('writing',!!s.text.trim()&&!v&&busy())
  const item=tr().items.at(-1)
  const executing=item?.kind==='tool'&&item.ok==null
  const title=executing?(item.name==='Bash'?commandTitle(item.label||''):(toolNames[item.name]||item.name)+' '+shortPath(item.label)):s.activity
  $('activity').textContent=title||'正在处理'
  drawSpeed(s.speed)
  const box=$('draft')
  box.hidden=!v||!(v.label||v.preview)
  if(!box.hidden){
    const isCommand=v.name==='Bash'
    if(box.dataset.kind!==v.name){
      box.dataset.kind=v.name
      $('draftIcon').replaceChildren(icon(toolIcons[v.name]||'file'))
    }
    $('draftName').textContent=shortPath(v.label)||(isCommand?'终端命令':'文件内容')
    $('draftSize').textContent=v.bytes?(isCommand?v.bytes+' B':v.lines+' 行'):''
    const tail=(v.preview||'').replace(/\n$/,'')
    const lines=tail.split('\n')
    $('draftLines').textContent=isCommand?'':lines.map((_,i)=>Math.max(1,v.lines-lines.length+i+1)).join('\n')
    $('draftText').textContent=tail
    $('draftText').parentElement.hidden=!tail
    if(box.open&&tail){
      $('draftText').scrollLeft=$('draftText').scrollWidth
    }
  }
  timer();down()
}
function timer(){
  if(!busy())return
  const secs=Math.max(0,Math.floor((Date.now()-clock)/1000))
  $('elapsed').textContent=(secs>=60?Math.floor(secs/60)+' 分 ':'')+secs%60+' 秒'+(s.step>1?' · 第 '+s.step+' 步':'')
}
setInterval(()=>{timer();if(webRetryAt&&s){webLabel();if(!webWait())webRetryAt=0}},1000)
function historyRows(parent,items,sidebar=false){
  parent.replaceChildren()
  for(const t of items){
    const b=button(null,t.title,()=>resume(t.id),'thread-row')
    b.classList.toggle('active',!home&&tr()?.id===t.id)
    b.classList.toggle('busy',busy()&&tr()?.id===t.id)
    b.title=t.title
    b.append(el('small','',sidebar?(t.pending?'待审阅':age(t.updated)):projectName(t.project)))
    if(!sidebar){parent.append(b);continue}
    const row=el('div','session-row')
    const archive=button('archive','',()=>archiveThread(t.id),'archive-action')
    archive.title='归档会话'
    archive.setAttribute('aria-label','归档会话 '+t.title)
    archive.disabled=busy()&&tr()?.id===t.id
    row.append(b,archive);parent.append(row)
  }
  if(!items.length)parent.append(el('p','','暂无会话'))
}
function projectRows(){
  const history=$('history'),groups=document.createDocumentFragment()
  for(const p of s.projects){
    const current=p.id===activeProject(),folded=foldedProjects.has(p.id)
    const group=el('div','project-group'),row=el('div','project')
    group.dataset.project=p.id
    const pick=button('folder',p.name,async()=>{
      if(!current)return switchProject({id:p.id})
      if(folded)foldedProjects.delete(p.id);else foldedProjects.add(p.id)
      projectRows()
    },'project-pick')
    pick.setAttribute('aria-expanded',String(!folded))
    if(current)pick.setAttribute('aria-current','true')
    pick.title=p.path
    pick.append(icon(folded?'right':'down'))
    const more=button('plus','',()=>createThread(p),'icon')
    more.title='在 '+p.name+' 中新建会话'
    more.setAttribute('aria-label',more.title)
    row.append(pick,more);group.append(row)
    if(!folded){
      const area=el('div','project-chats')
      historyRows(area,threads.filter(t=>t.project===p.id),true)
      group.append(area)
    }
    groups.append(group)
  }
  history.replaceChildren(groups)
}
function controls(){
  const text=input.value.trim(),go=connected&&!working&&!!s
  webLabel()
  $('webSearch').disabled=!go||busy()
  $('send').disabled=!go||!text
  $('send').hidden=busy()&&!text
  $('stop').hidden=!busy();$('stop').disabled=!go
  $('enqueue').hidden=!busy()||!text||!!s.queued
  $('input').placeholder=busy()?'补充本轮要求，或按 Tab 排队…':home||!tr()?.items.length?'描述一个任务，输入 @ 引用文件':'继续追问，输入 @ 引用文件'
  $('hint').textContent=busy()?'Enter 补充 · Tab 排队 · Esc 停止':'Enter 发送 · Shift Enter 换行'
  $('effort').textContent=efforts[home?effort:tr()?.effort]||'快速'
  const cfg=s?.connection
  const short=cfg?.name||'配置模型'
  $('modelShort').textContent=$('modelName').textContent=short
  $('model').title='模型与思考强度 · '+short+' · '+$('effort').textContent
  $('model').setAttribute('aria-label',$('model').title)
  $('model').disabled=!go
  const mode=permission(),label=modes[mode][0],shield=$('sandbox')
  $('permission').textContent=label
  shield.dataset.mode=mode
  shield.title='工作区权限 · '+label
  shield.setAttribute('aria-label',shield.title)
  shield.disabled=!go
}
function stats(c){return [el('span','plus','+'+c.plus),el('span','minus','−'+c.minus)]}
function render(){
  const t=tr(),p=home?null:t.pending
  const title=home?'新建任务':t.title||'新建任务'
  $('title').title=$('title').textContent=title
  document.title=home?'Fast Agent':title+' · Fast Agent'
  $('main').classList.toggle('empty',home||(!t.items.length&&!busy()))
  $('summary').replaceChildren(...(p?stats(p):[]))
  drawUsage(home?0:t.context)
  $('projectName').textContent=s.project.name
  $('projectCrumb').title=s.workspace
  projectRows()
  $('archiveCount').textContent=archived.length||''
  $('running').hidden=!busy()
  if(!home){transcript();drawLive()}
  else{$('log').replaceChildren();$('live').replaceChildren();$('latest').hidden=true}
  $('pending').hidden=busy()||!p
  if(p)$('pending').replaceChildren(icon('diff'),el('b','',p.files.length+' 个文件'),...stats(p),button('right','审阅改动',()=>openDrawer('review')))
  $('queue').hidden=!(s.queued||s.steering)
  if(!$('queue').hidden){
    const parts=[]
    if(s.steering)parts.push('待接收 · '+s.steering)
    if(s.queued)parts.push('下一轮 · '+s.queued)
    $('queue').replaceChildren(icon('queue'),el('span','',parts.join('　')))
    if(s.queued)$('queue').append(button(null,'取回',async()=>{
      const text=await action('unqueue')
      if(text){input.value+=text;input.focus();controls()}
    }))
  }
  if(drawer==='review'&&$('drawerBody').dataset.version!==diffVersion())guard(()=>openDrawer('review'))
  controls();timer();down()
}


const menu=$('menu'),dialog=$('dialog')
function dismiss(){menu.hidden=true;if(dialog.open)dialog.close()}
function closeSide(){$('layout').classList.remove('mobileSide')}
function closeDrawer(){drawer='';$('drawer').hidden=true;$('review').classList.remove('active')}
function modal(title){
  dismiss()
  $('modalTitle').textContent=title
  const b=$('dialogBody');b.replaceChildren();dialog.showModal();return b
}
function field(label,value){
  const n=el('div','field');n.append(el('b','',label),el('span','',value||'—'));return n
}
function settings(){
  const b=modal('设置与连接')
  const row=el('div','field'),buttons=el('div','toggle')
  for(const [key,name] of [['light','浅色'],['dark','深色'],['system','系统']]){
    const n=button(null,name,()=>{localStorage.theme=key;theme();settings()})
    if((localStorage.theme||'light')===key)n.classList.add('selected')
    buttons.append(n)
  }
  row.append(el('b','','外观'),buttons)
  b.append(row,button('layers','模型配置',configure,'settings-link'),field('模型',s?.model),field('工作区',s?.workspace),field('当前会话输出',fmt(home?0:tr()?.tokens||0)+' tokens'),field('连接',connected?'已连接':'连接中'))
  b.append(button('key','键盘快捷键',shortcuts))
}
const darkQuery=matchMedia('(prefers-color-scheme:dark)')
function theme(){
  document.documentElement.classList.toggle('dark',localStorage.theme==='dark'||(localStorage.theme==='system'&&darkQuery.matches))
}
theme();darkQuery.onchange=theme
function shortcuts(){
  const b=modal('键盘快捷键')
  for(const [k,v] of Object.entries({'新建任务':'Alt + N','搜索会话':'Ctrl + K','项目文件':'@','命令菜单':'/','发送或补充指令':'Enter','输入换行':'Shift + Enter','排队下一轮':'Tab','停止或关闭面板':'Esc','审阅改动':'Alt + D'}))b.append(field(k,v))
}
function search(){
  const b=modal('搜索会话'),q=el('input'),list=el('div')
  q.placeholder='输入会话标题或关键词'
  q.oninput=()=>historyRows(list,threads.filter(t=>(projectName(t.project)+' '+t.title).toLowerCase().includes(q.value.trim().toLowerCase())))
  q.onkeydown=e=>{if(e.key==='Enter')list.querySelector('button')?.click()}
  b.append(q,list);q.oninput();q.focus()
}
function revealHistory(id=activeProject()){
  foldedProjects.delete(id)
  projectRows()
  const group=Array.from($('history').children).find(n=>n.dataset.project===id)
  group?.firstChild.scrollIntoView({block:'nearest'})
}
async function switchProject(params){
  if(busy())throw new Error('请等待当前任务完成，或先停止任务再切换项目')
  const result=await action('project',params)
  if(tr()?.id!==result.thread)throw new Error('活动会话已变化，请重新选择项目')
  changeView(true);render();revealHistory();input.focus()
  toast('已打开项目 · '+s.project.name)
  files=null;getFiles().then(starters).catch(()=>{})
}
function projectDialog(){
  if(!s||!connected||working)return toast('请等连接就绪后再试')
  if(busy())return toast('请在当前任务结束后添加项目')
  const b=modal('添加项目'),box=el('div','folder-picker'),tabs=el('div','toggle')
  const roots=el('div','folder-roots'),path=el('input'),name=el('input')
  const bar=el('div','folder-bar'),list=el('div','folder-list'),actions=el('div','form-actions')
  const note=el('div','folder-note'),row=el('label','folder-create')
  let current,creating=false,loading=false,saving=false,sequence=0
  const openTab=button('folder','打开文件夹',()=>mode(false))
  const newTab=button('folderPlus','新建文件夹',()=>mode(true))
  const up=button('arrow','',()=>browse(current.parent),'icon')
  up.title='上一级';up.setAttribute('aria-label',up.title)
  const go=button(null,'前往',()=>browse(path.value.trim()))
  const confirm=button(null,'打开项目',async()=>{
    if(saving||loading)return
    const dest=target()
    if(!dest)return
    saving=true;update()
    try{await switchProject({path:dest,create:creating})}
    catch(e){saving=false;update();error(e.message)}
  },'primary')
  function target(){
    const base=path.value.trim().replace(/\/+$/,'')
    const leaf=name.value.trim()
    if(!base||creating&&(!leaf||leaf.startsWith('.')||/[\\/]/.test(leaf)))return ''
    return creating?base+'/'+leaf:base
  }
  function error(text){note.textContent=text;note.classList.add('invalid')}
  function update(){
    const dest=target()
    confirm.disabled=loading||saving||!dest||(!creating&&dest===current?.path&&!current.selectable)
    up.disabled=loading||saving||!current?.parent
    go.disabled=loading||saving||!path.value.trim()
    note.classList.remove('invalid')
    note.textContent=loading?'正在读取文件夹…':saving?'正在打开项目…':
      creating?(dest?'将新建 '+dest:'选择上方父目录，再填写新文件夹名称'):
      confirm.disabled?'请选择具体的项目文件夹':'将直接使用所选文件夹，原文件保留在原处'
  }
  function mode(create){
    if(saving)return
    creating=create;row.hidden=!create
    openTab.classList.toggle('selected',!create);newTab.classList.toggle('selected',create)
    openTab.setAttribute('aria-pressed',String(!create));newTab.setAttribute('aria-pressed',String(create))
    confirm.lastChild.textContent=create?'创建并打开':'打开项目'
    update()
    if(create)name.focus();else path.select()
  }
  async function browse(dest){
    if(saving)return
    const request=++sequence
    loading=true;update()
    try{
      const data=await call('folders',{path:dest})
      if(request!==sequence||!box.isConnected)return
      current=data;path.value=data.path;path.scrollLeft=path.scrollWidth
      roots.replaceChildren();list.replaceChildren()
      for(const [i,root] of data.roots.entries()){
        const tab=button(null,i===0?'项目目录':root.split('/').pop(),()=>browse(root))
        tab.title=root
        if(data.path===root)tab.classList.add('selected')
        roots.append(tab)
      }
      for(const folder of data.folders){
        const dir=button('folder',folder,()=>browse(data.path+'/'+folder))
        dir.append(icon('right'));dir.title=folder;list.append(dir)
      }
      if(!data.folders.length)list.append(el('p','empty-list','此处没有子文件夹'))
      list.scrollTop=0;loading=false;update()
    }catch(e){
      if(request!==sequence)return
      loading=false;update();error(e.message)
    }
  }
  tabs.append(openTab,newTab)
  path.placeholder='输入项目文件夹路径';path.setAttribute('aria-label','项目文件夹路径')
  name.placeholder='新文件夹名称';name.maxLength=150
  path.spellcheck=false;path.autocomplete=name.autocomplete='off'
  path.oninput=()=>{sequence++;loading=false;update()}
  path.onkeydown=e=>{if(e.key==='Enter'&&!e.isComposing)go.click()}
  name.oninput=update
  name.onkeydown=e=>{if(e.key==='Enter'&&!e.isComposing)confirm.click()}
  bar.append(up,path,go);row.append(el('span','','文件夹名称'),name)
  note.setAttribute('role','status')
  actions.append(button(null,'取消',dismiss),confirm)
  box.append(tabs,roots,bar,list,row,note,actions)
  b.append(el('p','','选择文件夹，或粘贴 Linux 路径后按 Enter。'),box)
  mode(false);browse('')
}
function createThread(project){
  if(!connected||!s||working)return toast('请等连接就绪后再试')
  if(busy())return toast('请先等待当前任务结束，或点击停止')
  const b=modal('在 '+project.name+' 中新建会话'),q=el('input')
  q.placeholder='会话名称（可选）';q.maxLength=100
  q.setAttribute('aria-label','会话名称')
  const actions=el('div','form-actions')
  const create=button('plus','新建会话',async()=>{
    create.disabled=true
    const result=await action('new',{project:project.id,text:q.value.trim()||'未命名会话'})
    if(result.thread!==tr()?.id)throw new Error('会话已创建，请从左侧列表打开')
    changeView(false);render();revealHistory();input.focus();toast('已在 '+project.name+' 中新建会话')
    getFiles().then(starters).catch(()=>{})
  },'primary')
  q.onkeydown=e=>{if(e.key==='Enter'&&!e.isComposing)create.click()}
  actions.append(button(null,'取消',dismiss),create)
  b.append(el('p','','留空时用第一条消息命名。会话共享项目文件，各自保留对话和待审阅的改动。'),field('文件夹',project.path),q,actions)
  q.focus()
}
async function archiveThread(id){
  if(!id||!threads.some(t=>t.id===id))throw new Error('请先选择要归档的会话')
  if(id===tr()?.id&&busy())throw new Error('当前任务还在运行，结束后可归档')
  await action('archive',{id})
  toast('已归档，可在左侧「已归档」中恢复')
}
function archiveList(){
  const b=modal('已归档'),q=el('input'),list=el('div','archive-list')
  q.placeholder='搜索已归档会话';q.setAttribute('aria-label',q.placeholder)
  function draw(){
    list.replaceChildren()
    for(const t of archived.filter(t=>t.title.toLowerCase().includes(q.value.trim().toLowerCase()))){
      const row=el('div','archive-item'),title=el('div')
      title.append(el('b','',t.title),el('small','',projectName(t.project)+' · '+new Date(t.updated).toLocaleDateString()+(t.pending?' · 待审阅':'')))
      row.append(title,button('undo','恢复',async()=>{
        await action('restore',{id:t.id})
        revealHistory(t.project);dismiss();toast('已恢复到 '+projectName(t.project)+' · '+t.title)
      }))
      list.append(row)
    }
    if(!list.children.length)list.append(el('p','empty-list',archived.length?'没有匹配的会话':'暂无已归档会话'))
  }
  q.oninput=draw
  b.append(q,list);draw();q.focus()
}
function configure(){
  const cfg=s?.connection
  if(!cfg||!connected||working)return toast('请等连接就绪后再试')
  if(cfg.managed)return toast('当前模型由 FastLLM Hub 管理，请在推理服务中切换')
  const b=modal('模型配置'),form=el('div','model-form')
  const base=el('input'),name=el('input'),key=el('input'),note=el('div','form-message')
  const modelList=el('div','model-list'),actions=el('div','form-actions')
  let cleared=false,version=0
  const label=(title,field)=>{
    const l=el('label')
    l.append(el('span','',title),field)
    field.autocomplete='off';field.spellcheck=false
    return l
  }
  base.value=cfg.base;base.type='url';base.placeholder='https://…/v1';base.maxLength=2048
  name.value=cfg.name;name.placeholder='选择或手动填写模型 ID';name.maxLength=256
  key.type='password';key.maxLength=4096
  dialog.addEventListener('close',()=>{key.value='';version++},{once:true})
  note.setAttribute('role','status')
  const sameBase=()=>base.value.trim().replace(/\/+$/,'')===cfg.base
  const clearKey=button(null,'移除密钥',()=>{cleared=!cleared;key.value='';reset()})
  const setNote=(text,err=false)=>{note.textContent=text;note.classList.toggle('invalid',err)}
  function reset(){
    version++;modelList.replaceChildren()
    const keep=cfg.has_key&&sameBase()&&!cleared
    key.placeholder=keep?'已保存，留空保持不变':'可选 · 使用 x-api-key'
    clearKey.hidden=!cfg.has_key||!sameBase()
    clearKey.lastChild.textContent=cleared?'保留原密钥':'移除密钥'
    setNote(busy()?'任务结束后可保存设置':cfg.has_key&&!sameBase()?'更换服务地址后不会沿用原密钥。':'')
    save.disabled=busy()
  }
  function params(){
    const p={base:base.value.trim(),name:name.value.trim(),revision:cfg.revision}
    if(key.value.trim()||cleared||!sameBase())p.key=key.value.trim()
    return p
  }
  const list=button('layers','获取模型列表',async()=>{
    const current=++version
    list.disabled=true;modelList.replaceChildren();setNote('正在从开发机请求模型列表…')
    try{
      const p=params()
      const ids=await call('models',{...p,name:cfg.name||'discovery'})
      if(version!==current||!form.isConnected)return
      setNote('发现 '+ids.length+' 个模型，点击选择')
      for(const id of ids){
        const select=button(null,id,()=>{name.value=id;modelList.replaceChildren();setNote('已选择 '+id+'，保存后生效')})
        if(id===name.value)select.append(icon('check'))
        modelList.append(select)
      }
    }catch(e){if(version===current)setNote(e.message,true)}
    finally{list.disabled=false}
  },'fetch-models')
  const save=button(null,'保存配置',async()=>{
    const p=params()
    if(!p.base||!p.name)return setNote('请填写服务地址和模型 ID',true)
    if(busy())return setNote('请等待当前任务结束后再保存',true)
    save.disabled=true;list.disabled=true;version++
    try{
      await action('configure',p)
      key.value='';dismiss();toast('已保存 · 下一条消息使用 '+p.name)
    }catch(e){setNote(e.message,true)}
    finally{save.disabled=false;list.disabled=false}
  },'primary')
  const defaults=button(null,'恢复默认模型',()=>{
    base.value=cfg.default_base;name.value=cfg.default_model;key.value='';cleared=true;reset()
    setNote('已填入默认值，点击保存配置后生效')
  })
  const options=el('div','model-tools')
  options.append(list,clearKey)
  if(cfg.default_base&&cfg.default_model)actions.append(defaults)
  actions.append(el('span','spacer'),button(null,'取消',dismiss),save)
  base.oninput=()=>{key.value='';reset()}
  key.oninput=reset
  name.onkeydown=e=>{if(e.key==='Enter'&&!e.isComposing)save.click()}
  form.append(label('服务地址',base),label('API Key',key),options,modelList,label('模型 ID',name),note,
    el('small','','仅支持 Messages API。配置对所有项目生效，下一次发送会将相关对话和代码交给所选服务。密钥明文保存在开发机的私有配置文件中。'),actions)
  b.append(el('p','','从开发机访问服务。地址可带 /v1，模型 ID 也可手动填写。'),form)
  key.autocomplete='new-password'
  reset();name.focus();name.select()
}
function rename(){
  const b=modal('重命名会话'),q=el('input')
  q.value=tr().title;q.maxLength=100
  const save=button(null,'保存',async()=>{await action('rename',{text:q.value});dismiss()},'primary')
  q.onkeydown=e=>{if(e.key==='Enter')save.click()}
  b.append(q,save);q.select()
}
function sandbox(){
  if(!s||!connected||working)return toast('请等连接就绪后再试')
  const b=modal('工作区权限'),list=el('div','mode-list')
  const key=draftId(),current=permission()
  const pending=!home&&!!tr()?.pending
  const save=async mode=>{
    if(key!==draftId()||current!==permission()||busy())throw new Error('会话状态已变化，请重新选择')
    if(home){draftMode=mode;controls()}
    else await action('permissions',{text:mode,confirm:mode==='auto'})
    dismiss();input.focus()
    toast('当前任务 · '+modes[mode][0])
  }
  for(const [mode,[label,desc,image]] of Object.entries(modes)){
    const selected=current===mode
    const item=button(image,'',()=>{
      if(selected)return dismiss()
      if(mode!=='auto')return save(mode)
      if(pending)return openDrawer('review')
      const box=modal('允许自动写入工作区？'),actions=el('div','mode-actions')
      box.append(el('p','','本会话中，Fast Agent 可自动新增、修改和删除当前项目内的文件。多次写入时只能撤销最近一次。请只对可信任务启用。'),
        field('工作区',s.workspace),field('生效范围','本会话，重新打开后仍生效'),actions)
      const back=button(null,'返回',sandbox)
      actions.append(back,button(null,'允许自动写入',()=>save(mode),'primary'))
      back.focus()
    })
    const copy=el('span')
    copy.append(el('b','',label+(mode==='review'?' · 默认':'')),el('small','',mode==='auto'&&pending?'当前有待审阅的改动。点击先审阅，或在新任务中启用。':desc))
    item.append(copy);item.disabled=busy()
    item.setAttribute('aria-pressed',String(selected))
    if(selected)item.append(icon('check'))
    list.append(item)
  }
  b.append(list,el('p','',busy()?'任务运行中，结束后可切换权限。':'仅对当前会话生效。每条命令可在自己的沙箱内访问 localhost，无法访问宿主机网络或外网。'),
    field('工作区',s.workspace),field('单轮上限','30 分钟 · 128k 输出 tokens'))
}
function popup(anchor,rows,heading=''){
  const wasOpen=!menu.hidden&&menu.anchor===anchor
  dismiss();if(wasOpen)return
  menu.replaceChildren()
  if(heading)menu.append(el('small','',heading))
  for(const [key,label,fn,on] of rows){
    const item=button(key,label,()=>{dismiss();return fn()})
    if(on)item.append(icon('check'))
    menu.append(item)
  }
  menu.hidden=false;menu.anchor=anchor
  const b=anchor.getBoundingClientRect(),w=menu.offsetWidth,h=menu.offsetHeight
  menu.style.left=Math.max(10,Math.min(b.left,window.innerWidth-w-10))+'px'
  menu.style.top=Math.max(8,b.bottom+h+15>window.innerHeight?b.top-h-8:b.bottom+7)+'px'
}
function model(anchor){
  const rows=[['settings','模型配置',configure]]
  if(!busy())rows.push(...Object.entries(efforts).map(([key,label])=>[null,label,async()=>{
    if(!home)await action('effort',{text:key})
    localStorage.effort=effort=key;controls()
  },key===(home?effort:tr().effort)]))
  popup(anchor,rows,s?.model||'模型与思考强度')
}
function fresh(){
  if(busy())return toast('请先等待当前任务结束，或点击停止')
  changeView(true);if(s)render();controls();input.focus()
  files=null;getFiles().then(starters).catch(()=>{})
}
async function resume(id){
  if(busy()&&tr()?.id!==id)throw new Error('请先等待当前任务结束，或点击停止')
  if(id!==tr()?.id)await action('resume',{id})
  changeView(false);render();revealHistory();input.focus()
}
function showMenu(anchor){
  const rows=[['key','键盘快捷键',shortcuts],['settings','设置与连接',settings]]
  if(!home&&tr()){
    if(!busy()&&tr().title)rows.unshift(['archive','归档会话',()=>archiveThread(tr().id)])
    if(!busy())rows.unshift(['compose','重命名会话',rename])
    rows.unshift(['copy','复制会话编号',()=>copy(tr().id)])
    if(tr().undo&&!tr().pending)rows.unshift(['undo','查看上次写入',()=>openDrawer('review')])
  }
  popup(anchor,rows)
}
function insertFile(path){
  const before=input.value.slice(0,input.selectionStart)
  const at=before.match(/(?:^|\s)@([^\s]*)$/)
  const start=at?input.selectionStart-at[1].length-1:input.selectionStart
  const text=(start&&!/\s/.test(input.value[start-1])?' ':'')+'@'+(path.includes(' ')?'"'+path+'"':path)+' '
  input.setRangeText(text,start,input.selectionEnd,'end')
  hideChoices();closeDrawer();input.focus();controls();stash()
}
async function getFiles(){
  if(!files){
    const id=activeProject(),result=await call('files')
    if(id!==activeProject())throw new Error('项目已切换，请重新选择文件')
    files=result
  }
  return [...new Set([...files,...(!home?tr()?.pending?.files||[]:[])])]
}
function emptyPanel(body,image,title,desc){
  const div=el('div','quiet')
  div.append(icon(image),el('b','',title),el('p','',desc));body.replaceChildren(div)
}
function diffVersion(){return [home,tr()?.id,tr()?.pending?.hash,tr()?.undo?.hash,busy(),permission()].join('_')}
function patchView(text){
  const result=document.createDocumentFragment()
  for(const chunk of text.split(/(?=^diff --git )/m)){
    const lines=chunk.trimEnd().split('\n'),d=el('details','patch')
    d.open=true
    const name=lines[0].split(' b/').slice(1).join(' b/')||lines[0]
    const head=el('summary'),rows=el('div','lines')
    let left=0,right=0,hunk=false,plus=0,minus=0
    for(const line of lines.slice(1)){
      const match=line.match(/^@@ -(\d+)(?:,\d+)? \+(\d+)/)
      if(match){left=Number(match[1]);right=Number(match[2]);hunk=true}
      if(!hunk&&/^(index |--- |\+\+\+ )/.test(line))continue
      const add=hunk&&line[0]==='+',del=hunk&&line[0]==='-',code=add||del||(hunk&&line[0]===' ')
      if(add)plus++;if(del)minus++
      const n=el('div','diff-line '+(add?'added':del?'removed':match?'hunk':''))
      n.append(el('span','',code&&!add?left++:''),el('span','',code&&!del?right++:''),line)
      rows.append(n)
    }
    head.append(icon('right','chev'),el('span','file-label',name),el('span','spacer'),...stats({plus,minus}))
    d.append(head,rows);result.append(d)
  }
  return result
}
async function openDrawer(kind){
  dismiss();closeSide()
  drawer=kind;$('drawer').hidden=false;$('review').classList.toggle('active',kind==='review')
  const b=$('drawerBody'),f=$('drawerFoot'),version=diffVersion()
  f.hidden=true;b.replaceChildren();b.dataset.version=version
  $('drawerTitle').textContent=kind==='files'?'项目文件':'审阅改动'
  if(kind==='files'){
    files=null
    const q=el('input'),list=el('div')
    q.placeholder='查找文件…';b.append(q,list);q.focus()
    const all=await getFiles()
    if(kind!==drawer)return
    q.oninput=()=>{
      const matches=all.filter(x=>x.toLowerCase().includes(q.value.toLowerCase()))
      list.replaceChildren()
      if(!matches.length)return emptyPanel(list,'folder',all.length?'没有匹配的文件':s.project.name+' 目录目前为空',all.length?'试试其他文件名':'可以先请 Fast Agent 创建一个项目。')
      for(const name of matches.slice(0,250)){
        const item=button('file',name,()=>insertFile(name),'file')
        item.querySelector('span').className='file-label';item.title='引用 '+name;item.append(icon('plus'));list.append(item)
      }
    }
    q.oninput();return
  }
  const t=tr()
  if(!t||home||!(t.pending||t.undo)||busy()){
    emptyPanel(b,'diff',busy()?'任务进行中':'暂无改动',busy()?'完成后可在这里查看改动。':modes[permission()][1])
    return
  }
  const undo=!t.pending
  const diff=await call('diff',{undo})
  if(kind!==drawer||version!==diffVersion())return
  const c=diff.change
  $('drawerTitle').textContent=undo?'上次写入的改动':'审阅改动'
  b.replaceChildren(patchView(diff.patch))
  const apply=button(undo?'undo':'check',undo?'撤销写入':'应用到工作区',async()=>{
    if(working||diffVersion()!==version)throw new Error('改动已更新，请重新审阅')
    apply.disabled=true
    try{
      await action(undo?'undo':'apply',{confirm:true,hash:c.hash})
      files=null;closeDrawer();toast(undo?'已撤销，补丁可重新审阅':'改动已写入 '+s.project.name+'/')
    }finally{apply.disabled=false}
  },'primary')
  f.replaceChildren(el('span','',c.files.length+' 个文件'),...stats(c),permission()==='read'?button('shield','只读 · 切换权限',sandbox):apply)
  f.hidden=false
}


const acts={
  web:webSettings,
  project:projectDialog,archived:archiveList,configure,
  new:fresh,search,settings,model,more:showMenu,sandbox,close:()=>dialog.open?dismiss():closeDrawer(),
  review:()=>drawer==='review'?closeDrawer():openDrawer('review'),
  files:()=>drawer==='files'?closeDrawer():openDrawer('files'),
  plus:a=>popup(a,[['browser','操作网页',browserDialog],['file','引用项目文件',()=>openDrawer('files')],['diff','审阅改动',()=>openDrawer('review')],['key','键盘快捷键',shortcuts]]),
  sidebar:()=>{$('layout').classList.toggle(matchMedia('(max-width:860px)').matches?'mobileSide':'collapsed')}
}
const commands=[
  ['browser','操作网页 · 输入网址或使用练习页',browserDialog],
  ['web','联网模式 · 不联网、自动联网、每轮搜索',webSettings],
  ['project','打开文件夹或新建项目',projectDialog],
  ['model','模型配置',configure],['archived','查看和恢复归档会话',archiveList],
  ['new','新建任务',fresh],['resume','搜索会话',search],['diff','审阅改动',()=>openDrawer('review')],
  ['files','引用文件',()=>openDrawer('files')],['effort','调整思考强度',()=>model($('model'))],
  ['permissions','切换工作区权限',sandbox],['status','查看工作区与模型',settings],['help','键盘快捷键',shortcuts]
]
let selection=0,choices=[],generation=0
function hideChoices(){generation++;$('complete').hidden=true;choices=[];selection=0}
function chooseCommand(fn){input.value='';hideChoices();controls();return fn()}
function drawChoices(){
  const c=$('complete')
  c.hidden=!choices.length;c.replaceChildren()
  choices.forEach(([name,desc,fn],i)=>{
    const n=button(null,name,fn,i===selection?'selected':'')
    n.append(el('small','',desc));c.append(n)
  })
  c.children[selection]?.scrollIntoView({block:'nearest'})
}
async function complete(){
  const q=input.value.slice(0,input.selectionStart)
  const byFile=q.match(/(?:^|\s)@([^\s]*)$/)
  const index=++generation;selection=0
  if(byFile){
    const all=await getFiles()
    if(generation!==index)return
    choices=all.filter(t=>t.toLowerCase().includes(byFile[1].toLowerCase())).slice(0,8).map(t=>[t,'引用',()=>insertFile(t)])
  }else if(/^\/[a-z]*$/.test(q)){
    choices=commands.filter(([name])=>name.startsWith(q.slice(1))).map(([key,label,fn])=>['/'+key,label,()=>chooseCommand(fn)])
  }else return hideChoices()
  drawChoices()
}
async function submit(queue=false){
  const raw=input.value,explicit=/^\/web(?:\s|$)/.test(raw.trim())
  const text=explicit?raw.trim().slice(4).trim():raw.trim()
  if(raw.trim()==='/browser')return chooseCommand(browserDialog)
  if(explicit&&busy())return toast('请等当前任务完成后再联网搜索')
  if(explicit&&!text)return chooseCommand(webSettings)
  if(explicit&&Object.hasOwn(webModes,text))return chooseCommand(()=>chooseWeb(text))
  if(!text||working||!connected)return
  if(choices.length&&!$('complete').hidden)return choices[selection][2]()
  if(!s?.connection?.name)return configure()
  const method=busy()?(queue?'queue':'steer'):home?'begin':'send'
  const previous=draftId()
  const mode=webMode()
  follow=true;hideChoices();closeDrawer()
  // Clear now so keystrokes during the round trip belong to the next task.
  input.value='';drafts.delete(previous);controls()
  try{
    await action(method,{text,web_mode:mode,...(explicit?{web_search:'force'}:{}),effort:home?effort:tr().effort,confirm:home&&draftMode==='auto'})
    if(home){changeView(false);render()}
    down(true)
  }catch(e){
    if(!input.value&&previous===draftId())input.value=raw
    throw e
  }finally{input.focus();controls();stash()}
}
function interrupt(){return action('interrupt')}
input.oninput=()=>{controls();stash();guard(complete)}
input.onkeydown=e=>{
  if(e.isComposing||e.keyCode===229)return
  if(choices.length&&['ArrowUp','ArrowDown','Tab','Enter'].includes(e.key)&&!e.shiftKey){
    e.preventDefault()
    if(['Tab','Enter'].includes(e.key))guard(choices[selection][2])
    else{selection=(selection+(e.key==='ArrowUp'?-1:1)+choices.length)%choices.length;drawChoices()}
  }else if(e.key==='Enter'&&!e.shiftKey){e.preventDefault();guard(()=>submit())}
  else if(e.key==='Tab'&&busy()&&input.value.trim()){e.preventDefault();guard(()=>submit(true))}
  else if(e.key==='ArrowUp'&&!input.value&&!home){
    const v=tr().items.findLast(v=>v.kind==='user')
    if(v){e.preventDefault();input.value=v.text;controls()}
  }
}
$('send').onclick=()=>guard(()=>submit())
$('stop').onclick=()=>guard(interrupt)
$('enqueue').onclick=()=>guard(()=>submit(true))
$('shade').onclick=closeSide
document.querySelectorAll('[data-act]').forEach(n=>n.onclick=()=>guard(()=>acts[n.dataset.act](n)))
function starters(list){
  const labels=list.length?['了解项目','排查问题','编写测试']:['创建小项目','调试示例','编写测试']
  document.querySelectorAll('#starters button').forEach((b,i)=>b.lastChild.textContent=labels[i])
}
document.querySelectorAll('#starters button').forEach((b,i)=>b.onclick=()=>{
  input.value=files?.length===0?[
    '请创建一个小型 Python 命令行项目，提供 README 和示例，并演示如何运行。',
    '请用一个最小示例演示如何定位并修复 Python 中的边界条件错误。',
    '请写一个简单的四则运算模块，补充单元测试并运行。'
  ][i]:prompts[i]
  input.focus();controls();stash()
})
document.addEventListener('pointerdown',e=>{
  if(!menu.contains(e.target)&&!menu.anchor?.contains(e.target))menu.hidden=true
  if(!$('inputBox').contains(e.target))hideChoices()
})
dialog.addEventListener('click',e=>{
  if(e.target===dialog){
    const r=dialog.getBoundingClientRect()
    if(e.clientX<r.left||e.clientX>r.right||e.clientY<r.top||e.clientY>r.bottom)dismiss()
  }
})
window.addEventListener('resize',()=>{menu.hidden=true;down()})
document.addEventListener('keydown',e=>{
  if(e.isComposing||dialog.open||e.defaultPrevented)return
  if(e.key==='Escape'){
    if(!menu.hidden)menu.hidden=true
    else if(choices.length)hideChoices()
    else if($('layout').classList.contains('mobileSide'))closeSide()
    else if(drawer)closeDrawer()
    else if(busy())guard(interrupt)
    return
  }
  const key=e.key.toLowerCase()
  if((e.ctrlKey||e.metaKey)&&key==='k'){e.preventDefault();search()}
  if(e.altKey&&key==='n'){e.preventDefault();fresh()}
  if(e.altKey&&key==='d'){e.preventDefault();guard(acts.review)}
})
document.addEventListener('visibilitychange',()=>{if(!document.hidden&&connected)sync(true).catch(()=>{})})
watch()
