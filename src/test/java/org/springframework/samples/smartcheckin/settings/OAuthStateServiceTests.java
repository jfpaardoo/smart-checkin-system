package org.springframework.samples.smartcheckin.settings;

import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.CsvSource;
import org.springframework.test.util.ReflectionTestUtils;

import java.util.Optional;

import static org.junit.jupiter.api.Assertions.*;

class OAuthStateServiceTests {

    private OAuthStateService oAuthStateService;

    @BeforeEach
    void setUp() {
        oAuthStateService = new OAuthStateService();
        ReflectionTestUtils.setField(oAuthStateService, "configuredFrontendUrl", "http://localhost:3000");
        ReflectionTestUtils.setField(oAuthStateService, "allowedOrigins", "http://localhost:3000,http://localhost:*,https://smart-checkin-system.onrender.com");
        ReflectionTestUtils.setField(oAuthStateService, "frontendSettingsPath", "/admin/cloud-settings");
    }

    @Test
    void testGenerateStateAndConsumeSuccessfully() {
        String state = oAuthStateService.generateState("adminUser", "http://localhost:3000");
        assertNotNull(state);
        assertFalse(state.isBlank());

        Optional<OAuthStateService.OAuthStateItem> itemOpt = oAuthStateService.validateAndConsumeState(state);
        assertTrue(itemOpt.isPresent());
        assertEquals("adminUser", itemOpt.get().adminUsername());
        assertEquals("http://localhost:3000/admin/cloud-settings", itemOpt.get().targetFrontendUrl());

        // Single-use: consuming again should fail
        Optional<OAuthStateService.OAuthStateItem> replayOpt = oAuthStateService.validateAndConsumeState(state);
        assertTrue(replayOpt.isEmpty());
    }

    @Test
    void testValidateInvalidOrUnknownState() {
        assertTrue(oAuthStateService.validateAndConsumeState(null).isEmpty());
        assertTrue(oAuthStateService.validateAndConsumeState("").isEmpty());
        assertTrue(oAuthStateService.validateAndConsumeState("non-existent-state").isEmpty());
    }

    @ParameterizedTest
    @CsvSource({
        "https://evil-attacker.com, http://localhost:3000/admin/cloud-settings",
        "https://smart-checkin-system.onrender.com, https://smart-checkin-system.onrender.com/admin/cloud-settings",
        "http://localhost:54112, http://localhost:54112/admin/cloud-settings"
    })
    void testOriginValidationAndRedirectTarget(String requestedOrigin, String expectedTargetUrl) {
        String state = oAuthStateService.generateState("adminUser", requestedOrigin);
        Optional<OAuthStateService.OAuthStateItem> itemOpt = oAuthStateService.validateAndConsumeState(state);

        assertTrue(itemOpt.isPresent());
        assertEquals(expectedTargetUrl, itemOpt.get().targetFrontendUrl());
    }
}
