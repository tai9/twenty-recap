import type { RecapEffort, RecapModel, Settings } from "../api";
import { t } from "../strings";
import { Radios } from "./Radios";

const MODELS: RecapModel[] = ["default", "opus", "sonnet", "haiku"];
const EFFORTS: RecapEffort[] = ["default", "low", "medium", "high"];

/** Which model writes the recap, and how hard it thinks. */
export function RecapChoice({ model, effort, explain = false, onChange }: {
  model: RecapModel; effort: RecapEffort; explain?: boolean; onChange: (patch: Partial<Pick<Settings, "recapModel" | "recapEffort">>) => void;
}) {
  return (
    <div className={explain ? "space-y-5" : "space-y-3"}>
      <Radios small title={t.recapChoice.model} body={explain ? t.recapChoice.modelBody : undefined} value={model} options={MODELS.map((value) => ({ value, label: t.recapChoice.models[value] }))} onChange={(recapModel) => onChange({ recapModel })} />
      <Radios small title={t.recapChoice.effort} body={explain ? t.recapChoice.effortBody : undefined} value={effort} options={EFFORTS.map((value) => ({ value, label: t.recapChoice.efforts[value] }))} onChange={(recapEffort) => onChange({ recapEffort })} />
    </div>
  );
}
