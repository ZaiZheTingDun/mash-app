import { version } from "../src-tauri/tauri.conf.json";

interface FeatureToggleEnv {
  DEV: boolean;
  VITE_FEATURE_CRAFT_ESSENCE_ENHANCEMENT?: string;
  VITE_FEATURE_FRIEND_POINT_SUMMON?: string;
  VITE_FEATURE_RANK_UP_QUEST?: string;
  VITE_FEATURE_INTERLUDE?: string;
  VITE_FEATURE_CV_DEBUG?: string;
  VITE_FEATURE_BENCH?: string;
  VITE_FEATURE_TURN_ATTACK_MODES?: string;
  VITE_FEATURE_TILTED_STAR_ORBITS_BACKGROUND?: string;
  VITE_FEATURE_AUTO_BATTLE?: string;
}

export interface FeatureToggles {
  craftEssenceEnhancement: boolean;
  friendPointSummon: boolean;
  rankUpQuest: boolean;
  interlude: boolean;
  cvDebug: boolean;
  bench: boolean;
  turnAttackModes: boolean;
  settingsDebug: boolean;
  tiltedStarOrbitsBackground: boolean;
  autoBattle: boolean;
}

function envFlag(value: string | undefined, fallback: boolean): boolean {
  if (value == null || value.trim() === "") return fallback;
  const normalized = value.trim().toLowerCase();
  return ["1", "true", "yes", "on", "enabled"].includes(normalized);
}

export function createFeatureToggles(env: FeatureToggleEnv, appVersion: string): FeatureToggles {
  const debugAvailableByDefault = env.DEV || /-beta\.[1-9]\d*$/.test(appVersion);
  return {
    craftEssenceEnhancement: envFlag(
      env.VITE_FEATURE_CRAFT_ESSENCE_ENHANCEMENT,
      true
    ),
    friendPointSummon: envFlag(
      env.VITE_FEATURE_FRIEND_POINT_SUMMON,
      true
    ),
    rankUpQuest: envFlag(env.VITE_FEATURE_RANK_UP_QUEST, true),
    interlude: envFlag(env.VITE_FEATURE_INTERLUDE, true),
    cvDebug: envFlag(env.VITE_FEATURE_CV_DEBUG, debugAvailableByDefault),
    bench: envFlag(env.VITE_FEATURE_BENCH, env.DEV),
    turnAttackModes: envFlag(env.VITE_FEATURE_TURN_ATTACK_MODES, true),
    settingsDebug: debugAvailableByDefault,
    tiltedStarOrbitsBackground: envFlag(env.VITE_FEATURE_TILTED_STAR_ORBITS_BACKGROUND, true),
    autoBattle: envFlag(env.VITE_FEATURE_AUTO_BATTLE, true),
  };
}

export const featureToggles = createFeatureToggles(import.meta.env, version);
