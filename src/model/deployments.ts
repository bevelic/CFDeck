import { invoke } from '@tauri-apps/api/core'
import type { ListPage } from './dns'

type Outcome<T> = {Ok:T} | {Err:{message:string}}
export type Worker = {id:string;modifiedOn:string|null;lastDeployedFrom:string|null}
type WorkerDeployment = {id:string;createdOn:string|null;source:string|null;versions:{versionId:string;percentage:number|null}[]}
type WorkerDomain = {hostname:string;enabled:boolean|null;environment:string|null}
type WorkerDetail = {deployments:Outcome<WorkerDeployment[]>;domains:Outcome<WorkerDomain[]>}
export type PagesDeployment = {
  id:string;environment:string|null;createdOn:string|null;latestStage:{name:string;status:string}|null;isSkipped:boolean|null
}
type PagesDomain = {name:string;status:string|null}
type Project = {name:string;subdomain:string|null;productionBranch:string|null;latestDeployment:PagesDeployment|null}
type PagesDetail = {deployments:Outcome<ListPage<PagesDeployment>>;domains:Outcome<ListPage<PagesDomain>>}

export function stageLabel(deployment: PagesDeployment | null) {
  if (!deployment) return 'Unknown'
  if (deployment.isSkipped) return 'skipped'
  const stage = deployment.latestStage
  if (!stage) return 'Unknown'
  return stage.status === 'success' && stage.name !== 'deploy' ? 'Stage completed' : stage.status
}

export function retryable(deployment:PagesDeployment) {
  return deployment.isSkipped !== true && deployment.latestStage?.status === 'failure'
}

export const deployApi = {
  workers: (id:string) => invoke<Worker[]>('cf_workers',{id}),
  worker: (id:string,script:string) => invoke<WorkerDetail>('cf_worker_detail',{id,script}),
  projects: (id:string,page:number) => invoke<ListPage<Project>>('cf_pages_projects',{id,page}),
  pages: (id:string,project:string,deploymentPage:number,domainPage:number) =>
    invoke<PagesDetail>('cf_pages_detail',{id,project,deploymentPage,domainPage}),
  retry: (id:string,project:string,deployment:string) => invoke<PagesDeployment>('cf_pages_retry',{id,project,deployment}),
}

export const sampleWorkers: Worker[] = [{id:'harbor-api',modifiedOn:'2026-12-05T11:22:11Z',lastDeployedFrom:'wrangler'}]
export const sampleWorker: WorkerDetail = {
  deployments:{Ok:[{id:'deploy-demo',createdOn:'2026-12-05T11:22:11Z',source:'wrangler',
    versions:[{versionId:'v-blue',percentage:75},{versionId:'v-green',percentage:25}]}]},
  domains:{Ok:[{hostname:'api.harbor.example',enabled:true,environment:'production'}]},
}
export const sampleDeployment: PagesDeployment = {
  id:'demo-project-build',environment:'preview',createdOn:'2026-12-06T08:15:00Z',latestStage:{name:'build',status:'failure'},isSkipped:false,
}
export function sampleProjects(retries: PagesDeployment[]): ListPage<Project> {
  return {totalPages:1,items:[{name:'harbor-web',subdomain:'harbor-web.pages.test',
    productionBranch:'main',latestDeployment:retries[0] ?? sampleDeployment}]}
}
export function samplePages(retries: PagesDeployment[]): PagesDetail {
  return {
    deployments:{Ok:{totalPages:1,items:[...retries,sampleDeployment,{
      id:'demo-project-production',environment:'production',createdOn:'2026-12-05T18:20:00Z',
      latestStage:{name:'deploy',status:'success'},isSkipped:false,
    }]}},
    domains:{Ok:{totalPages:1,items:[{name:'harbor.example',status:'active'}]}},
  }
}
