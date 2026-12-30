export interface ServantNameAlias {
  ids: number[];
  nameJp?: string | null;
  nameCn?: string | null;
  nameTw?: string | null;
}

export interface Servant {
  id: number;
  variantKey: string;
  faceId?: number | null;
  name_cn: string;
  name_cn_server?: string;
  searchNames?: string[];
  name_jp: string;
  nameTW?: string;
  name_en: string;
  name_other?: string;
  overWriteServantNames?: ServantNameAlias[];
  class: string;
  rarity: number;
  noblePhantasmName?: string | null;
  noblePhantasmCard?: "buster" | "arts" | "quick" | null;
}
