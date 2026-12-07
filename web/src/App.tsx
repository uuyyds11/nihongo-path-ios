import React from "react";
import { BrowserRouter, Routes, Route, Navigate } from "react-router-dom";
import { MobileShell } from "@/components/MobileShell";
import { MobileHomePage } from "@/pages/MobileHomePage";
import { MobileTodayPage } from "@/pages/MobileTodayPage";
import { MobileDrillsPage } from "@/pages/MobileDrillsPage";
import { MobileImmersePage } from "@/pages/MobileImmersePage";
import { MobileMePage } from "@/pages/MobileMePage";

export const App: React.FC = () => {
  return (
    <BrowserRouter>
      <MobileShell>
        <Routes>
          <Route path="/" element={<MobileHomePage />} />
          <Route path="/today" element={<MobileTodayPage />} />
          <Route path="/drills" element={<MobileDrillsPage />} />
          <Route path="/immerse" element={<MobileImmersePage />} />
          <Route path="/me" element={<MobileMePage />} />
          <Route path="*" element={<Navigate to="/" replace />} />
        </Routes>
      </MobileShell>
    </BrowserRouter>
  );
};
