import init, { Session } from '../../../bindings/js/dist/meshine_runtime.js'
import { mountMixer } from './mixer'

await init()
mountMixer(new Session())
