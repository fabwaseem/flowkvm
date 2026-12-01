import {
  BatteryCharging01Icon,
  BatteryEmptyIcon,
  BatteryFullIcon,
  BatteryLowIcon,
  BatteryMedium01Icon,
  Wifi01Icon,
} from "@hugeicons/core-free-icons";
import { Ico } from "@/components/ui/fluent";
import type { DeviceStatus } from "@/lib/api";
import { t } from "@/lib/i18n";
import { cn } from "@/lib/utils";

/** Battery and Wi-Fi signal a PC reported, as small icons with the numbers. */
export function DeviceBadges({ status, className }: { status: DeviceStatus | null | undefined; className?: string }) {
  if (!status || (status.battery == null && status.wifi == null)) return null;
  const b = status.battery;
  const batteryIcon =
    b == null ? null : status.charging ? BatteryCharging01Icon : b < 10 ? BatteryEmptyIcon : b < 35 ? BatteryLowIcon : b < 75 ? BatteryMedium01Icon : BatteryFullIcon;
  return (
    <span className={cn("inline-flex items-center gap-2.5 text-caption text-fg-2 tabular", className)}>
      {b != null && batteryIcon && (
        <span
          className={cn("inline-flex items-center gap-1", b < 15 && !status.charging && "text-danger")}
          title={`${t("Battery")} ${b}%${status.charging ? ` · ${t("charging")}` : ""}`}
        >
          <Ico icon={batteryIcon} size={15} />
          {b}%
        </span>
      )}
      {status.wifi != null && (
        <span className="inline-flex items-center gap-1" title={`${t("Wi-Fi signal")} ${status.wifi}%`}>
          <Ico icon={Wifi01Icon} size={14} />
          {status.wifi}%
        </span>
      )}
    </span>
  );
}
