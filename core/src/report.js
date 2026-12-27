((title,filter)=>{
  // Read only the main document. Omit URL queries, fragments and form values.
  const clean=x=>String(x??'').replace(/\s+/g,' ').trim().slice(0,240)
  const path=x=>{
    if(!x)return '—'
    try{const u=new URL(x,document.baseURI);return /^https?:$/.test(u.protocol)?u.host+u.pathname:u.protocol}
    catch{return 'Invalid URL'}
  }
  const label=e=>e.localName+(e.id?'#'+e.id:'')+Array.from(e.classList).slice(0,2).map(x=>'.'+x).join('')
  const tag=e=>[label(e),clean(e.getAttribute('aria-label')||e.getAttribute('title'))]
  const ms=x=>Number.isFinite(x)?x.toFixed(1)+' ms':'—'
  const kb=x=>Number.isFinite(x)?(x/1024).toFixed(1)+' KiB':'—'
  const size=e=>[e.clientWidth+' × '+e.clientHeight]
  const attr=k=>e=>[label(e),e.getAttribute(k)]
  const css=k=>e=>[label(e),getComputedStyle(e).getPropertyValue(k)]
  const nodes=(q,format=tag,keep=()=>true)=>Array.from(document.querySelectorAll(q)).slice(0,5000).filter(keep).map(format)
  const styled=(k,test)=>nodes('body,body *',css(k),e=>test(getComputedStyle(e).getPropertyValue(k),e))
  const counts=items=>{
    const map=new Map()
    for(const x of items)map.set(x,(map.get(x)||0)+1)
    return [...map].sort((a,b)=>b[1]-a[1])
  }
  const totals=(q,key)=>counts(nodes(q,key).filter(Boolean))
  const resources=()=>performance.getEntriesByType('resource').slice(-3000)
  const net=(keep=()=>true,by='startTime')=>resources().filter(keep).sort((a,b)=>b[by]-a[by]).map(r=>[r.initiatorType,ms(r.duration),kb(r.transferSize),path(r.name)])
  const nav=()=>performance.getEntriesByType('navigation')[0]||{}
  const gap=(end,start)=>ms(nav()[end]-nav()[start])
  const fonts=()=>Array.from(document.fonts||[])
  const link=e=>[label(e),path(e.href)]
  const missingTarget=e=>{
    if(e.hash.length<=1)return false
    try{return !document.getElementById(decodeURIComponent(e.hash.slice(1)))}
    catch{return true}
  }
  const source=e=>[label(e),path(e.currentSrc||e.src)]
  const image=e=>[...source(e),e.naturalWidth+' × '+e.naturalHeight,'→',...size(e)]
  const media=e=>[...source(e),e.paused?'Paused':'Playing',e.muted?'Muted':'Sound',e.currentTime.toFixed(1)+' s']
  const field=e=>[label(e),e.type,e.required?'Required':'Optional']
  const named=e=>e.hasAttribute('aria-label')||e.hasAttribute('aria-labelledby')||e.labels?.length||e.title
  const anim=()=>document.getAnimations?.()||[]
  const motion=a=>[a.animationName||a.transitionProperty||a.id||'Animation',a.effect?.target?label(a.effect.target):'—',a.playState,ms(a.currentTime)]
  const match=s=>matchMedia(s).matches?'Yes':'No'
  const pairs=obj=>Object.entries(obj)
  let result
  try{
    const rows=(/*REPORT*/)
    const f=filter.trim().toLowerCase()
    const hits=rows.map(row=>row.map(clean).filter(Boolean).join('   ·   ')).filter(s=>s.toLowerCase().includes(f))
    result=[title+'    '+hits.length+' / '+rows.length,'',...hits.slice(0,150)]
    if(!hits.length)result.push('No matches in this snapshot.')
    if(hits.length>150)result.push('Showing 150 results. Filter to narrow the list.')
  }catch(error){result=[title,'Report unavailable: '+clean(error)]}
  return encodeURIComponent(result.join('\n').slice(0,24000).replace(/[\uD800-\uDFFF]/g,'�'))
})
