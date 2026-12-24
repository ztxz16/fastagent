// Fixed script in a CDP isolated world. Arguments are serialized data, never source.
({action,ref,step,direction,save})=>{
  const compact=(v,n=110)=>String(v||'').replace(/\s+/g,' ').trim().slice(0,n)
  const usable=e=>{
    const r=e.getBoundingClientRect(),s=getComputedStyle(e)
    return r.width>0&&r.height>0&&s.visibility!=='hidden'&&s.display!=='none'&&s.opacity!=='0'
  }
  const allowed=e=>!e.matches('input[type=password],input[type=file],input[type=hidden],[autocomplete*=password],[autocomplete*=one-time-code],[autocomplete^=cc-]')
  const point=e=>{
    const r=e.getBoundingClientRect()
    return {x:Math.floor(r.left+r.width/2),y:Math.floor(r.top+r.height/2)}
  }
  if(action==='snapshot'){
    const nodes=new Map(),items=[]
    const selector='a[href],button,input,textarea,select,summary,[role=button],[role=link],[role=checkbox],[role=tab],[contenteditable=true],[tabindex="0"]'
    for(const e of document.querySelectorAll(selector)){
      if(items.length>=48)break
      if(!allowed(e)||!usable(e))continue
      const r=e.getBoundingClientRect()
      if(r.bottom<0||r.top>=innerHeight||r.right<0||r.left>=innerWidth)continue
      const id=step*100+nodes.size+1
      const role=e.getAttribute('role')||(e.tagName==='INPUT'?e.type:e.localName)
      const label=compact(e.getAttribute('aria-label')||e.labels?.[0]?.innerText||e.placeholder||e.innerText||e.title||e.alt||e.querySelector('img')?.alt||e.name||e.id||role)
      nodes.set(id,{e,href:e.getAttribute('href'),label})
      items.push('['+id+'] '+role+' '+label+(e.disabled?' (disabled)':'')+(e.checked?' (checked)':'')+(e.hasAttribute('download')?(save?' (download)':' (只读，禁止下载)'):''))
    }
    globalThis.__fastRefs=nodes
    let lines=[],chars=0,count=0
    const walker=document.createTreeWalker(document.body||document.documentElement,NodeFilter.SHOW_TEXT)
    while(walker.nextNode()&&chars<3400&&++count<16000){
      const n=walker.currentNode,e=n.parentElement
      if(!e||!n.textContent.trim()||e.closest('script,style,noscript,textarea,select,[hidden],[aria-hidden=true]'))continue
      const r=e.getBoundingClientRect()
      if(r.bottom<=0||r.top>=innerHeight||r.width<=0||getComputedStyle(e).visibility==='hidden')continue
      const t=compact(n.textContent,Math.min(800,3400-chars))
      lines.push(t);chars+=t.length
    }
    return {url:location.href,title:compact(document.title),ready:document.readyState,
      status:performance.getEntriesByType('navigation')[0]?.responseStatus,
      position:Math.round(scrollY)+'/'+Math.max(0,(document.scrollingElement?.scrollHeight||0)-innerHeight),
      controls:items.join('\n'),text:lines.join(' ').slice(0,3400)}
  }
  if(action==='scroll'){
    scrollBy({top:(direction==='up'?-1:1)*Math.round(innerHeight*.82),behavior:'instant'});return {ok:true}
  }
  const item=globalThis.__fastRefs?.get(Number(ref)),e=item?.e
  if(!e?.isConnected||!usable(e)||!allowed(e)||e.disabled||e.getAttribute('href')!==item.href)
    return {error:'目标已变化，请 snapshot 后使用新编号'}
  if(e.hasAttribute('download')&&action!=='download')
    return {error:save?'请使用 download 操作获取此文件':'只读模式禁止下载。请向用户说明权限限制，无需重试或搜索。'}
  if(action==='type'){
    if(!e.matches('input:not([type]),input[type=text],input[type=search],input[type=url],textarea,[contenteditable=true]')||e.readOnly)
      return {error:'仅允许输入非敏感的普通文本'}
    e.focus()
    if(document.activeElement!==e)return {error:'输入框未获得焦点'}
    if(e.select)e.select()
    else{const range=document.createRange();range.selectNodeContents(e);const sel=getSelection();sel.removeAllRanges();sel.addRange(range)}
    return {ok:true}
  }
  if(action==='press'){
    e.focus()
    if(document.activeElement!==e)return {error:'元素未获得焦点'}
    return {ok:true}
  }
  e.scrollIntoView({block:'center',inline:'center',behavior:'instant'})
  const pt=point(e),top=document.elementFromPoint(pt.x,pt.y)
  if(!top||!e.contains(top))return {error:'目标被遮挡，请重新读取页面'}
  if(e.localName==='a'&&e.target)e.target='_self'
  if(action==='download'&&e.localName==='a'&&!e.hasAttribute('download'))e.setAttribute('download','')
  return pt
}
