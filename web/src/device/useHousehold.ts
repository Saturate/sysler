import { useEffect, useSyncExternalStore } from 'react'
import type { Household, HouseholdState } from './household'

export function useHousehold(household: Household): HouseholdState {
  useEffect(() => household.keepUpToDate(), [household])
  return useSyncExternalStore(household.subscribe, household.current)
}
