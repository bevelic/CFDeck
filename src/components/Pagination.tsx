import { useLanguage } from './Language'
import { Button } from './ui/button'

export function Pagination({page,total,count,onPage,pageSize=50}: {page:number;total:number|null;count:number;pageSize?:number;onPage:(page:number)=>void}) {
  const {t} = useLanguage()
  const more = total == null ? count >= pageSize : page < total
  if (page===1 && !more) return null
  return <div className="actions list-pages">
    <Button disabled={page===1} onClick={() => onPage(page-1)}>{t('Previous')}</Button>
    <span>{t('Page {page}',{page})}</span>
    <Button disabled={!more} onClick={() => onPage(page+1)}>{t('Next')}</Button>
  </div>
}

