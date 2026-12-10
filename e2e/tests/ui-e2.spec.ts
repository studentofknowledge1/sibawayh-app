import { expect, test } from "@playwright/test";
import { fromMenu, item, start } from "./ui";

test("the icon by the search field opens an Arabic keyboard; its keys type into the field where the cursor is, replacing a selection; it closes again", async ({
  page,
}) => {
  await start(page);
  const icon = page.getByRole("button", { name: "لوحة المفاتيح العربية" });
  const keys = page.getByRole("group", { name: "مفاتيح الحروف العربية" });
  const box = page.getByRole("searchbox");
  await expect(keys).toHaveCount(0);
  await icon.click();
  await expect(icon).toHaveAttribute("aria-expanded", "true");
  for (const k of ["ك", "ت", "ب", "ب"]) await keys.getByRole("button", { name: k, exact: true }).click();
  await expect(box).toHaveValue("كتبب");
  await keys.getByRole("button", { name: "احذف ما قبل المؤشر" }).click();
  await expect(box).toHaveValue("كتب");
  // a haraka where the cursor is, after the first letter
  await box.evaluate((b: HTMLInputElement) => b.setSelectionRange(1, 1));
  await keys.getByRole("button", { name: "فتحة" }).click();
  await expect(box).toHaveValue("كَتب");
  await expect(box).toBeFocused();
  // a selection is replaced by the key: كتاب, its letters 1 to 3 selected, then ل
  await box.fill("كتاب");
  await box.evaluate((b: HTMLInputElement) => b.setSelectionRange(1, 3));
  await keys.getByRole("button", { name: "ل", exact: true }).click();
  await expect(box).toHaveValue("كلب");
  await expect(box).toBeFocused();
  // the alif wasla and the rarer marks: typed as they are, and searched as the letters (ٱ as ا, the marks off)
  await box.fill("");
  for (const k of ["ٱ", "ل", "ك", "ت"]) await keys.getByRole("button", { name: k, exact: true }).click();
  for (const k of ["ألف خنجرية", "مدة", "همزة فوق الحرف", "همزة تحت الحرف"]) await keys.getByRole("button", { name: k }).click();
  await expect(box).toHaveValue("ٱلكت\u0670\u0653\u0654\u0655");
  await box.fill("كَتب");
  await box.press("Enter");
  await expect(item(page, "كتب")).toBeVisible();
  await icon.click();
  await expect(keys).toHaveCount(0);
  await expect(icon).toHaveAttribute("aria-expanded", "false");
});

test("Escape closes the virtual keyboard; the field keeps its text and the focus", async ({ page }) => {
  await start(page);
  const icon = page.getByRole("button", { name: "لوحة المفاتيح العربية" });
  const keys = page.getByRole("group", { name: "مفاتيح الحروف العربية" });
  const box = page.getByRole("searchbox");
  await icon.click();
  await keys.getByRole("button", { name: "ك", exact: true }).click();
  await box.press("Escape");
  await expect(keys).toHaveCount(0);
  await expect(icon).toHaveAttribute("aria-expanded", "false");
  await expect(box).toHaveValue("ك");
  await expect(box).toBeFocused();
  // from a key too
  await icon.click();
  await keys.getByRole("button", { name: "ت", exact: true }).press("Escape");
  await expect(keys).toHaveCount(0);
  await expect(box).toHaveValue("ك");
  await expect(box).toBeFocused();
});

test(
  "Escape closes the virtual keyboard and leaves the focus in another field where it was",
  async ({ page }) => {
    await start(page);
    await page.getByRole("button", { name: "لوحة المفاتيح العربية" }).click();
    await fromMenu(page, "الإعدادات");
    const size = page.getByRole("complementary", { name: "الإعدادات" }).getByRole("spinbutton", { name: "حجم الخط" });
    await size.focus();
    await size.press("Escape");
    await expect(page.getByRole("group", { name: "مفاتيح الحروف العربية" })).toHaveCount(0);
    await expect(size).toBeFocused();
  },
);
