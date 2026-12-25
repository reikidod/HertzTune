(()=>{"use strict";
const $=s=>document.querySelector(s),$$=s=>[...document.querySelectorAll(s)],items=window.HERTZTUNE_TWEAKS||[];
const categoryLabels={Gaming:"Игры",Input:"Устройства ввода",Windows:"Windows",Accessibility:"Специальные возможности",Network:"Сеть",System:"Система",Visual:"Интерфейс",Privacy:"Конфиденциальность"};
const riskLabels={Low:"Низкий риск",Moderate:"Средний риск",Experimental:"Экспериментальный",High:"Высокий риск"};
const evidenceLabels={Measured:"Есть опубликованные измерения",Reasoned:"Техническое обоснование",NoData:"Нет подтверждённых замеров"};
const state={category:"all",risk:"all",query:""};
const esc=value=>String(value??"").replace(/[&<>"']/g,char=>({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"}[char]));
const pathFor=item=>item.hive==="CurrentUser"?"HKEY_CURRENT_USER":"HKEY_LOCAL_MACHINE";
function card(item){const warning=item.warning?'<p class="warning"><strong>Что учесть:</strong> '+esc(item.warning)+'</p>':"";const reboot=item.requiresReboot?"Перезагрузка нужна":"Перезагрузка не отмечена";
return '<article class="tweak-card"><div class="tweak-main"><div class="tweak-top"><span class="tweak-category">'+esc(categoryLabels[item.category])+'</span><span class="risk-pill risk-'+item.risk.toLowerCase()+'">'+esc(riskLabels[item.risk])+'</span></div><h3>'+esc(item.title)+'</h3><p class="tweak-description">'+esc(item.description)+'</p><div class="tweak-impact"><strong>ЧТО ДАЁТ</strong><p>'+esc(item.evidenceNote)+'</p></div><div class="tweak-meta"><span class="evidence-pill">'+esc(evidenceLabels[item.evidence])+'</span><span class="reboot-note">'+reboot+'</span></div></div><details class="tweak-details"><summary>Подробнее о настройке</summary><div class="details-content"><p><strong>Как работает:</strong> '+esc(item.details)+'</p>'+warning+'<div class="registry-box"><span>РАСПОЛОЖЕНИЕ В РЕЕСТРЕ · '+esc(item.hiveLabel)+'</span><code>'+esc(pathFor(item))+'\\'+esc(item.keyPath)+'<br>'+esc(item.valueName)+' = '+esc(item.enabledData)+' ('+esc(item.valueType)+')</code></div></div></details></article>'}
function render(){const filtered=items.filter(item=>(state.category==="all"||item.category===state.category)&&(state.risk==="all"||item.risk===state.risk)&&(!state.query||[item.title,item.description,item.details,item.evidenceNote,item.warning,item.keyPath,item.valueName].filter(Boolean).join(" ").toLocaleLowerCase("ru").includes(state.query)));
const list=$("#tweak-list"),empty=$("#catalog-empty");if(!list||!empty)return;
list.innerHTML=filtered.map(card).join("");list.hidden=filtered.length===0;empty.hidden=filtered.length!==0;
$("#catalog-total").textContent=items.length;$("#catalog-visible").textContent=filtered.length;
$$("[data-category]").forEach(button=>button.classList.toggle("active",button.dataset.category===state.category));
const all=$("#category-filters [data-category=all]");if(all)all.innerHTML="Все <span>"+items.length+"</span>";
}
$("#tweak-search")?.addEventListener("input",event=>{state.query=event.target.value.trim().toLocaleLowerCase("ru");render()});
$("#risk-filter")?.addEventListener("change",event=>{state.risk=event.target.value;render()});
$("#category-filters")?.addEventListener("click",event=>{const button=event.target.closest("[data-category]");if(!button)return;state.category=button.dataset.category;render()});
$("#reset-filters")?.addEventListener("click",()=>{state.category="all";state.risk="all";state.query="";$("#tweak-search").value="";$("#risk-filter").value="all";render()});
document.addEventListener("keydown",event=>{if(event.key==="/"&&!/input|textarea|select/i.test(document.activeElement?.tagName||"")){event.preventDefault();$("#tweak-search")?.focus()}if(event.key==="Escape"&&document.activeElement===$("#tweak-search")){$("#tweak-search").value="";state.query="";render()}});
const menu=$(".menu-toggle"),nav=$("#primary-nav");function closeMenu(){nav?.classList.remove("open");menu?.setAttribute("aria-expanded","false")}
menu?.addEventListener("click",()=>{const open=menu.getAttribute("aria-expanded")!=="true";menu.setAttribute("aria-expanded",String(open));nav?.classList.toggle("open",open)});
nav?.querySelectorAll("a").forEach(link=>link.addEventListener("click",closeMenu));
document.addEventListener("click",event=>{if(nav&&!nav.contains(event.target)&&menu&&!menu.contains(event.target))closeMenu()});
const progress=$(".page-progress");let ticking=false;window.addEventListener("scroll",()=>{if(ticking)return;ticking=true;requestAnimationFrame(()=>{const max=document.documentElement.scrollHeight-innerHeight;progress.style.width=(max>0?scrollY/max*100:0)+"%";ticking=false})},{passive:true});
const revealObserver="IntersectionObserver"in window?new IntersectionObserver(entries=>entries.forEach(entry=>{if(entry.isIntersecting){entry.target.classList.add("is-visible");revealObserver.unobserve(entry.target)}}),{threshold:.12}):null;
$$(".reveal").forEach(node=>revealObserver?revealObserver.observe(node):node.classList.add("is-visible"));
render();
})();