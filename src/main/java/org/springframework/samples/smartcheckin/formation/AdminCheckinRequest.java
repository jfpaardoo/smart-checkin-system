package org.springframework.samples.smartcheckin.formation;

import lombok.Getter;
import lombok.Setter;

@Getter
@Setter
public class AdminCheckinRequest {
    private Boolean withinWorkingHours;
}
