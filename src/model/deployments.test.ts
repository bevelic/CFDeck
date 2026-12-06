import { expect,it } from 'vitest'
import { retryable,sampleDeployment,stageLabel } from './deployments'

it('does not report a successful build stage as a successful Pages deployment',()=>{
  const build={...sampleDeployment,latestStage:{name:'build',status:'success'}}
  const deploy={...sampleDeployment,latestStage:{name:'deploy',status:'success'}}
  expect(stageLabel(build)).toBe('Stage completed')
  expect(stageLabel(deploy)).toBe('success')
  expect(retryable(build)).toBe(false)
  expect(retryable(sampleDeployment)).toBe(true)
  expect(retryable({...sampleDeployment,isSkipped:true})).toBe(false)
})
